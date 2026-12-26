// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"log/slog"
	"math/rand/v2"
	"slices"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

const (
	// defaultPoll is how often the control document of a channel in use is
	// asked for. Kill switches and a refusal of the runtime take effect within
	// it, well inside the propagation target of SYN-060.
	defaultPoll = 15 * time.Second
	// staleAfter is how many polls a document may be old before a caller waits
	// for a newer one: the channel was not in use, or nothing polls.
	staleAfter = 2
	// idleAfter is how long a channel is polled after its last use.
	idleAfter = 10 * time.Minute
	// pollers is how many channels are asked about at the same time.
	pollers = 4
)

// ControlView is what the control document of a channel and the manifest of a
// release say about running it. It is a snapshot: a session asks for a new one
// with each step. Flags and experiments are given as they are, since their
// evaluation belongs to the executor.
type ControlView struct {
	// doc is nil when no document is signed for the channel yet.
	doc      *controldoc.Document
	switches switches
	now      func() time.Time
}

// NewControlView is what a control document says that the caller has
// verified, nil for none. Releases makes its views itself; this one is for
// what stands in its place, such as a preview or a test of another package.
func NewControlView(doc *controldoc.Document, now func() time.Time) ControlView {
	return ControlView{doc: doc, now: now}
}

// Version is the version of the control document, 0 when there is none.
func (v ControlView) Version() uint64 {
	if v.doc == nil {
		return 0
	}
	return v.doc.Version
}

// Kills reports whether a kill switch disables one thing: a plugin by its
// key, a page, an action graph or a data source by its ID, a function by its
// name (REL-060). Switches stay in force after the document has expired.
func (v ControlView) Kills(scope controldoc.Scope, target string) bool {
	if scope == controldoc.ScopePlugin && slices.Contains(v.switches.KillSwitches, target) {
		return true
	}
	return v.doc != nil && slices.Contains(v.doc.KillSwitches, controldoc.KillSwitch{Scope: scope, Target: target})
}

// AppKilled reports whether the whole app is switched off.
func (v ControlView) AppKilled() bool { return v.switches.AppKillSwitch }

// Killed reports whether a place in the app is disabled: the app, the plugin,
// the page, or one of the action graphs. An empty page is not asked about.
func (v ControlView) Killed(plugin, page string, actions ...string) bool {
	return v.AppKilled() || v.Kills(controldoc.ScopePlugin, plugin) ||
		page != "" && v.Kills(controldoc.ScopePage, page) ||
		slices.ContainsFunc(actions, func(a string) bool { return v.Kills(controldoc.ScopeActionGraph, a) })
}

// ForcedRollback returns the release the channel is forced back to. As on a
// device, an expired document orders nothing.
func (v ControlView) ForcedRollback() (sequence int64, ok bool) {
	if v.doc == nil || v.doc.ForcedRollback == nil || v.Expired() {
		return 0, false
	}
	return int64(v.doc.ForcedRollback.ReleaseSequence), true //nolint:gosec // G115: a sequence is a positive int64 where it is made
}

// Flags are the feature flags of the environment (ABT-006).
func (v ControlView) Flags() []controldoc.FlagValue {
	if v.doc == nil {
		return nil
	}
	return v.doc.Flags
}

// Experiments are the running experiments (ABT-001).
func (v ControlView) Experiments() []controldoc.Allocation {
	if v.doc == nil {
		return nil
	}
	return v.doc.Experiments
}

// Holdout is the share kept out of every experiment, or nil (ABT-004).
func (v ControlView) Holdout() *controldoc.Holdout {
	if v.doc == nil {
		return nil
	}
	return v.doc.Holdout
}

// Expired reports whether the document is past its expiry.
func (v ControlView) Expired() bool { return v.doc != nil && !v.now().Before(v.doc.ExpiresAt) }

// controls is what a channel has of its control document. The channel's lock
// guards it.
type controls struct {
	doc  *controldoc.Document
	etag string
	// checked is when the api role last answered, with a document or without
	// one, and retry is when a failed call is worth repeating.
	checked, retry time.Time
	err            error
}

// expired reports whether the document held is past its expiry.
func (c controls) expired(now time.Time) bool { return c.doc != nil && !now.Before(c.doc.ExpiresAt) }

// freshControl makes sure that the channel's control document is one the
// device would act on: asked for within the last polls, or else at least
// verified and not expired.
func (r *Releases) freshControl(ctx context.Context, ch *channel) error {
	now := r.now()
	ch.mu.Lock()
	c := ch.controls
	ch.mu.Unlock()
	known := !c.checked.IsZero()
	if known && now.Sub(c.checked) < staleAfter*r.poll && !c.expired(now) {
		return nil
	}
	err := c.err
	if !now.Before(c.retry) {
		err = r.fetchControl(ctx, ch)
	}
	if err == nil {
		ch.mu.Lock()
		c = ch.controls
		ch.mu.Unlock()
	}
	switch {
	case c.expired(now):
		return unavailable(updatemeta.ErrExpired, "the control document of the channel has expired")
	case err != nil && !known:
		return unavailable(err, "the channel has no verified control document")
	}
	return nil
}

// fetchControl asks for the channel's control document and keeps it when it
// is genuine. Callers that come together share one call.
func (r *Releases) fetchControl(ctx context.Context, ch *channel) error {
	_, _, err := r.controlling.do(ctx, ch, callTimeout, func(ctx context.Context) (struct{}, error) {
		err := r.askControl(ctx, ch)
		if err != nil {
			r.report(ctx, ch, "the control document could not be used; the last verified one stays in force", err)
			ch.mu.Lock()
			ch.controls.err, ch.controls.retry = err, r.now().Add(retryAfter)
			ch.mu.Unlock()
		}
		return struct{}{}, err
	})
	return err
}

func (r *Releases) askControl(ctx context.Context, ch *channel) error {
	epoch, err := r.client.current()
	if err != nil {
		return err
	}
	ch.mu.Lock()
	held := ch.controls
	ch.mu.Unlock()
	res, err := r.client.control(ctx, &runtimepb.GetControlRequest{
		AppId: ch.at.app, EnvironmentId: ch.at.environment, Channel: ch.name, IfNoneMatch: held.etag,
	})
	next := controls{doc: held.doc, etag: held.etag, checked: r.now()}
	switch {
	case isMissing(err) || err == nil && !res.GetNotModified() && len(res.GetSigned()) == 0:
		// Nothing is signed for the channel yet. One that had a document does
		// not lose it.
	case err != nil:
		return err
	case !res.GetNotModified():
		doc, err := ch.trust.control(ctx, res.GetSigned(), updatemeta.ControlScope{App: ch.at.app, Environment: ch.at.key, Channel: ch.name})
		if err != nil {
			return err
		}
		next.doc, next.etag = &doc, res.GetEtag()
	}
	ch.mu.Lock()
	defer ch.mu.Unlock()
	if r.client.holds(epoch) {
		ch.controls = next
	}
	return nil
}

// Run polls the control documents of the channels in use, and the timestamps
// of their environments, until ctx ends. Without it the documents are only
// asked for when a caller finds them old.
func (r *Releases) Run(ctx context.Context) {
	// Instances that started together must not ask together for ever.
	timer := time.NewTimer(r.jittered())
	defer timer.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-timer.C:
		}
		r.pollOnce(ctx)
		timer.Reset(r.jittered())
	}
}

// jittered is the time between two polls, up to a fifth shorter.
func (r *Releases) jittered() time.Duration {
	return r.poll - rand.N(r.poll/5+1) //nolint:gosec // G404: spreads calls, no secret
}

// pollOnce asks about each channel in use, a few at a time.
func (r *Releases) pollOnce(ctx context.Context) {
	if _, err := r.client.current(); err != nil {
		return
	}
	var wg sync.WaitGroup
	slots := make(chan struct{}, pollers)
	for _, ch := range r.inUse() {
		slots <- struct{}{}
		wg.Go(func() {
			defer func() { <-slots }()
			// Failures are reported where they happen.
			_ = r.fetchControl(ctx, ch)
			r.refreshTimestamp(ctx, ch)
		})
	}
	wg.Wait()
}

// refreshTimestamp has the environment's newest timestamp verified. A failure
// changes nothing: the last verified state serves until its own expiry.
func (r *Releases) refreshTimestamp(ctx context.Context, ch *channel) {
	if err := ch.trust.refresh(ctx, retryAfter); err != nil {
		r.report(ctx, ch, "the update metadata could not be refreshed", err)
	}
}

// report logs a failure that is not the caller's and counts it. The error
// names environments and versions, never a person or a key.
func (r *Releases) report(ctx context.Context, ch *channel, what string, err error) {
	outcome := outcomeFailed
	if isUnverified(err) {
		outcome = outcomeUnverified
	}
	r.metrics.updates.WithLabelValues(outcome).Inc()
	r.log.WarnContext(ctx, what, slog.String("app", ch.at.app), slog.String("environment", ch.at.key),
		slog.String("channel", ch.name), slog.String("error", err.Error()))
}
