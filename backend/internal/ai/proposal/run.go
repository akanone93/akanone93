// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Later says that a request cannot run now and when to try again. It is no
// failure.
type Later struct{ After time.Duration }

// Error says it in words.
func (l Later) Error() string { return "proposal: try again in " + l.After.String() }

const (
	// busy is how long a request waits when too many others run.
	busy = 2 * time.Second
	// mostAttempts is how often a request may change its process. One that
	// brings down every process it runs in must end some time.
	mostAttempts = 5
	// closing is the time to write down how a request ended after its own
	// context has.
	closing = 10 * time.Second
)

// Why a run ends early, as the cause of its context.
var (
	// errLost: the request was cancelled, or another process has it.
	errLost = errors.New("proposal: the request is no longer this process's")
	// errStopped: this process stops.
	errStopped = errors.New("proposal: the process stops")
	// errTooLong: the request took longer than ai.jobDuration.
	errTooLong = errors.New("proposal: the request took too long")
)

// job is a request this process works on.
type job struct {
	s   *Service
	org string
	// row is the request as claimed; its attempts tell this run from a later
	// one.
	row dbgen.AiProposal
	lim limits.Set
	// answers counts the stored answers, counted is true once the request
	// was counted as one use.
	answers int32
	counted bool
}

// Run runs a queued request to its end. A request that has ended or is gone
// is no failure. The error is Later when it has to wait, and otherwise
// something the queue should try again.
func (s *Service) Run(ctx context.Context, organizationID, id string) error {
	uid, err := parseID(id, "proposal")
	if err != nil {
		return err
	}
	select {
	case <-s.stop:
		return Later{After: busy} // for another process
	default:
	}
	j, err := s.claim(ctx, organizationID, uid)
	if err != nil || j == nil {
		return err
	}
	return j.run(ctx)
}

// claim takes a request, if there is one and the organisation and the person
// have room for one more at the same time. It returns nil when there is
// nothing to do.
func (s *Service) claim(ctx context.Context, organizationID string, id pgtype.UUID) (*job, error) {
	var out *job
	err := s.inTx(ctx, organizationID, "", func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		if err := q.LockAIRequests(ctx, organizationID); err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		row, err := q.GetAIProposal(ctx, id)
		if errors.Is(err, pgx.ErrNoRows) || err == nil && !Status(row.Status).Active() {
			return nil
		}
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		lim, err := s.o.Limits(ctx, tx, organizationID, storage.ID(row.AppID))
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		n, err := q.CountAIRequests(ctx, dbgen.CountAIRequestsParams{OrganizationID: row.OrganizationID, UserID: row.UserID})
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		if n.Running >= lim.Get(limits.AiConcurrentPerOrganization) || n.RunningOfUser >= lim.Get(limits.AiConcurrentPerUser) {
			return Later{After: busy}
		}
		row, err = q.ClaimAIProposal(ctx, dbgen.ClaimAIProposalParams{ID: id, Lease: interval(s.o.Lease)})
		if errors.Is(err, pgx.ErrNoRows) {
			return Later{After: s.o.Lease} // another process has it
		}
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		out = &job{s: s, org: organizationID, row: row, lim: lim, counted: row.Calls > 0}
		return nil
	})
	return out, err
}

// interval converts a duration.
func interval(d time.Duration) pgtype.Interval {
	return pgtype.Interval{Microseconds: d.Microseconds(), Valid: true}
}

// run works on the request while it is this process's.
func (j *job) run(ctx context.Context) error {
	own, cancel := context.WithCancelCause(ctx)
	defer cancel(nil)
	deadline := storage.Time(j.row.StartedAt).Add(time.Duration(j.lim.Get(limits.AiJobDuration)) * time.Millisecond)
	own, release := context.WithDeadlineCause(own, deadline, errTooLong)
	defer release()
	var wg sync.WaitGroup
	wg.Go(func() { j.keep(own, cancel) })

	var result *loop.Result
	var failure error
	if j.row.Attempts <= mostAttempts {
		result, failure = j.work(own)
	} else {
		failure = plxerr.New(plxerr.InternalServerError, "the request broke off too often; ask again")
	}
	cause := context.Cause(own)
	cancel(nil)
	wg.Wait()

	// What is left to write must be written also when ctx has ended.
	end, done := context.WithTimeout(context.WithoutCancel(ctx), closing)
	defer done()
	switch {
	case errors.Is(cause, errLost):
		return nil
	case failure != nil && errors.Is(cause, errTooLong):
		failure = plxerr.New(plxerr.LimitExceeded, "the request took longer than the limit ai.jobDuration = %d ms", j.lim.Get(limits.AiJobDuration))
	case cause != nil && failure != nil:
		return j.giveBack(end)
	}
	return j.finish(end, result, failure)
}

// keep renews the lease and watches for the end of the request until ctx is
// done.
func (j *job) keep(ctx context.Context, cancel context.CancelCauseFunc) {
	id := storage.ID(j.row.ID)
	var notices <-chan []byte
	if sub, err := j.s.o.Notifier.Subscribe(ctx, stopChannel(j.org, id)); err == nil {
		defer sub.Close()
		notices = sub.Messages()
	}
	ticker := time.NewTicker(j.s.o.Lease / 3)
	defer ticker.Stop()
	renewed := time.Now()
	for {
		select {
		case <-ctx.Done():
			return
		case <-j.s.stop:
			cancel(errStopped)
			return
		case _, open := <-notices:
			if !open {
				notices = nil
				continue
			}
		case <-ticker.C:
		}
		at := time.Now()
		var rows int64
		err := j.s.inTx(ctx, j.org, "", func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) (err error) {
			rows, err = q.RenewAIProposal(ctx, dbgen.RenewAIProposalParams{ID: j.row.ID, Attempts: j.row.Attempts, Lease: interval(j.s.o.Lease)})
			return err //nolint:wrapcheck // only looked at here
		})
		switch {
		case err == nil && rows == 0, err != nil && time.Since(renewed) > j.s.o.Lease:
			cancel(errLost)
			return
		case err == nil:
			renewed = at
		}
	}
}

// giveBack puts the request back into the queue, for another process or a
// later attempt.
func (j *job) giveBack(ctx context.Context) error {
	err := j.s.inTx(ctx, j.org, "", func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		_, err := q.ReleaseAIProposal(ctx, dbgen.ReleaseAIProposalParams{ID: j.row.ID, Attempts: j.row.Attempts})
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return fmt.Errorf("proposal: give a request back: %w", err)
	}
	return Later{}
}

// finish stores how the request ended and tells whoever waits for it.
func (j *job) finish(ctx context.Context, result *loop.Result, failure error) error {
	if result == nil {
		result = &loop.Result{}
	}
	end := dbgen.FinishAIProposalParams{
		ID: j.row.ID, Attempts: j.row.Attempts, Status: string(Ready), PromptVersion: result.PromptVersion,
		Repairs: int32(result.Repairs), Summary: result.Summary, //nolint:gosec // bounded by ai.repairAttempts
	}
	if failure != nil {
		end.Status = string(Failed)
		end.ErrorCode, end.ErrorMessage = j.explain(ctx, failure)
		result.Changes = nil
	}
	var err error
	if end.Changes, err = list(result.Changes); err != nil {
		return err
	}
	if end.Warnings, err = list(result.Warnings); err != nil {
		return err
	}
	if end.Diagnostics, err = list(result.Errors); err != nil {
		return err
	}
	var out *Proposal
	err = j.s.inTx(ctx, j.org, "", func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := q.FinishAIProposal(ctx, end)
		if errors.Is(err, pgx.ErrNoRows) {
			return nil // cancelled or taken over at the last moment
		}
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		p, err := j.s.proposal(row)
		if err != nil {
			return err
		}
		out = &p
		if err := q.DeleteAIAnswers(ctx, row.ID); err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		if err := replace(ctx, q, p); err != nil {
			return err
		}
		return j.s.record(ctx, tx, j.org, auth.System(j.org).Actor(), audit.AIAnswered, p.ID, answered(p))
	})
	if err != nil {
		return err
	}
	if out != nil {
		j.s.ended(ctx, j.org, *out)
	}
	return nil
}

// replace closes the proposal that a finished one refines.
func replace(ctx context.Context, q *dbgen.Queries, p Proposal) error {
	if p.Status != Ready || p.Follows == "" {
		return nil
	}
	earlier, err := q.GetAIProposalForUpdate(ctx, storage.MustUUID(p.Follows))
	if errors.Is(err, pgx.ErrNoRows) {
		return nil
	}
	if err != nil {
		return fmt.Errorf("proposal: %w", err)
	}
	if Status(earlier.Status) != Ready {
		return nil // decided in the meantime
	}
	if _, err := q.DecideAIProposal(ctx, dbgen.DecideAIProposalParams{ID: earlier.ID, Status: string(Replaced), Accepted: []int32{}}); err != nil {
		return fmt.Errorf("proposal: %w", err)
	}
	return nil
}

// explain returns the code and the words for a failure. What is not a domain
// error is the operator's to know: it goes to the log.
func (j *job) explain(ctx context.Context, failure error) (code, message string) {
	var known *plxerr.Error
	if errors.As(failure, &known) {
		return known.Code.String(), known.Message
	}
	j.s.o.Log.ErrorContext(ctx, "an AI request failed", slog.String("proposal", storage.ID(j.row.ID)), slog.Any("error", failure))
	return plxerr.InternalServerError.String(), "the request failed inside the server; its log says why"
}

// list encodes a list for a column that holds one.
func list[T any](v []T) ([]byte, error) {
	if len(v) == 0 {
		return []byte("[]"), nil
	}
	out, err := json.Marshal(v)
	if err != nil {
		return nil, fmt.Errorf("proposal: %w", err)
	}
	return out, nil
}

// ended tells watchers, the process that runs a request, and the metrics
// that it ended. The database holds the result already, so nothing is lost
// when a notice is.
func (s *Service) ended(ctx context.Context, organizationID string, p Proposal) {
	log := progressLog(organizationID, p.ID)
	if err := s.o.Logs.LogDelete(ctx, log); err != nil {
		s.o.Log.DebugContext(ctx, "the progress of an AI request stays until it expires", slog.Any("error", err))
	}
	s.notify(ctx, progressChannel(organizationID, p.ID))
	if p.Status == Cancelled {
		s.notify(ctx, stopChannel(organizationID, p.ID))
	}
	s.o.Finished(Outcome{
		Task: p.Task, Status: p.Status, Code: p.ErrorCode, Took: p.FinishedAt.Sub(p.CreatedAt), Repairs: p.Repairs,
	})
}

// notify publishes a notice without content.
func (s *Service) notify(ctx context.Context, channel string) {
	if err := s.o.Notifier.Publish(ctx, channel, nil); err != nil {
		s.o.Log.DebugContext(ctx, "a notice about an AI request was not sent", slog.Any("error", err))
	}
}
