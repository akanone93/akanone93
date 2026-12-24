// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Update is one message to a watcher.
type Update struct {
	Status Status
	// Step is how far the request is; nil when only the status is news.
	Step *Step
	// Proposal is the finished one, in the last message.
	Proposal *Proposal
}

// heartbeat is how often a watcher's rights are looked at again, and a
// message is sent that keeps an idle connection open.
const heartbeat = 25 * time.Second

// watcher follows one request for one person.
type watcher struct {
	s  *Service
	p  auth.Principal
	id string
	// refresh resolves the person anew.
	refresh func(context.Context) (auth.Principal, error)
	send    func(Update) error
	// notices say that there is something to look at; nil when the cache
	// cannot tell.
	notices <-chan []byte
	// status is the last one sent, cursor the last step.
	status Status
	cursor string
}

// Watch sends how far a request of the caller is, until it has ended; the
// last message holds the proposal. At every heartbeat refresh resolves the
// caller anew, and its error ends the stream (SEC-101). The steps are for
// the eye and may be missed; the status and the result come from the
// database.
func (s *Service) Watch(ctx context.Context, p auth.Principal, id string, refresh func(context.Context) (auth.Principal, error), send func(Update) error) error {
	if _, err := parseID(id, "proposal"); err != nil {
		return err
	}
	w := &watcher{s: s, p: p, id: id, refresh: refresh, send: send}
	// Subscribed before the first look, so that nothing falls in between.
	if sub, err := s.o.Notifier.Subscribe(ctx, progressChannel(p.OrganizationID, id)); err == nil {
		defer sub.Close()
		w.notices = sub.Messages()
	}
	poll := time.NewTicker(s.o.Poll)
	defer poll.Stop()
	beat := time.NewTicker(heartbeat)
	defer beat.Stop()
	if err := w.follow(ctx, poll.C, beat.C); ctx.Err() == nil {
		return err
	}
	return nil // the watcher has gone away
}

// follow looks at the request and its steps until the request has ended.
func (w *watcher) follow(ctx context.Context, poll, beat <-chan time.Time) error {
	look, noticed := true, false
	for {
		if look {
			if ended, err := w.look(ctx); ended || err != nil {
				return err
			}
		}
		steps, missed, err := w.steps(ctx)
		if err != nil {
			return err
		}
		// A notice without a step says that the request has ended.
		if look, noticed = missed || noticed && steps == 0, false; look {
			continue
		}
		select {
		case <-ctx.Done():
			return nil
		case _, noticed = <-w.notices:
			w.lost(noticed)
		case <-poll:
			look = true
		case <-beat:
			if err := w.beat(ctx); err != nil {
				return err
			}
			look = true
		}
	}
}

// lost stops waiting for notices when the cache sends no more.
func (w *watcher) lost(open bool) {
	if !open {
		w.notices = nil
	}
}

// beat looks at the person's rights again and keeps the connection open.
func (w *watcher) beat(ctx context.Context) (err error) {
	if w.p, err = w.refresh(ctx); err != nil {
		return err
	}
	return w.send(Update{Status: w.status})
}

// look reads the request. It sends a new status, sends the proposal when the
// request has ended, and queues the request again when its process is gone.
func (w *watcher) look(ctx context.Context) (ended bool, err error) {
	var row dbgen.AiProposal
	var p Proposal
	err = w.s.inTx(ctx, w.p.OrganizationID, w.p.UserID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) (err error) {
		if row, err = w.s.mine(ctx, q, w.p, w.id); err != nil {
			return err
		}
		p, err = w.s.proposal(row)
		return err
	})
	if err != nil {
		return false, err
	}
	if !p.Status.Active() {
		return true, w.send(Update{Status: p.Status, Proposal: &p})
	}
	if p.Status == Running && storage.Time(row.LeaseUntil).Before(w.s.o.Now()) {
		if err := w.s.requeue(ctx, w.p.OrganizationID, p.ID); err != nil {
			return false, err
		}
	}
	if p.Status == w.status {
		return false, nil
	}
	w.status = p.Status
	return false, w.send(Update{Status: p.Status})
}

// steps sends the steps that arrived. missed is true when the log is not
// there any more, which can mean that the request has ended.
func (w *watcher) steps(ctx context.Context) (sent int, missed bool, err error) {
	log := progressLog(w.p.OrganizationID, w.id)
	entries, err := w.s.o.Logs.LogRead(ctx, log, w.cursor, progressEntries)
	if errors.Is(err, cache.ErrLogGap) {
		w.cursor = "" // from the oldest step there is
		return 0, true, nil
	}
	if err != nil {
		return 0, false, nil //nolint:nilerr // the database says the rest at the next poll
	}
	for _, e := range entries {
		w.cursor = e.ID
		var step Step
		if json.Unmarshal(e.Payload, &step) != nil {
			continue
		}
		if err := w.send(Update{Status: Running, Step: &step}); err != nil {
			return 0, false, err
		}
		w.status = Running
	}
	return len(entries), false, nil
}

// requeue queues a request again whose process is gone, if nobody else has
// done it yet.
func (s *Service) requeue(ctx context.Context, organizationID, id string) error {
	uid, err := parseID(id, "proposal")
	if err != nil {
		return err
	}
	return s.inTx(ctx, organizationID, "", func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		rows, err := q.RequeueAIProposal(ctx, uid)
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		if rows == 0 {
			return nil
		}
		if err := s.o.Queue(ctx, tx, organizationID, id); err != nil {
			return fmt.Errorf("proposal: queue a request again: %w", err)
		}
		return nil
	})
}

// Sweep deletes an organisation's proposals whose time is up, with prompts
// and results (AI-043), and queues requests again that nobody works on. It
// returns how many it deleted.
func (s *Service) Sweep(ctx context.Context, organizationID string) (int64, error) {
	org, err := parseID(organizationID, "organisation")
	if err != nil {
		return 0, err
	}
	var total int64
	for {
		var rows int64
		err := s.inTx(ctx, organizationID, "", func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) (err error) {
			rows, err = q.DeleteExpiredAIProposals(ctx, dbgen.DeleteExpiredAIProposalsParams{OrganizationID: org, Batch: sweepBatch})
			return err //nolint:wrapcheck // wrapped below
		})
		if err != nil {
			return total, fmt.Errorf("proposal: %w", err)
		}
		if total += rows; rows < sweepBatch {
			break
		}
	}
	return total, s.revive(ctx, organizationID)
}

// sweepBatch is how many requests one statement of the sweep handles.
const sweepBatch = 100

// revive queues requests again whose process is gone or whose job was lost.
func (s *Service) revive(ctx context.Context, organizationID string) error {
	return s.inTx(ctx, organizationID, "", func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		stale, err := q.ListStaleAIProposals(ctx, dbgen.ListStaleAIProposalsParams{OrganizationID: storage.MustUUID(organizationID), Batch: sweepBatch})
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		for _, id := range stale {
			if _, err := q.RequeueAIProposal(ctx, id); err != nil {
				return fmt.Errorf("proposal: %w", err)
			}
			if err := s.o.Queue(ctx, tx, organizationID, storage.ID(id)); err != nil {
				return fmt.Errorf("proposal: queue a request again: %w", err)
			}
		}
		return nil
	})
}
