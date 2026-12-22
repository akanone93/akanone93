// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussd

import (
	"context"
	"errors"
	"log/slog"
	"net/http"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// running is an adapter the role has started.
type running struct {
	Configured
	// guard is the role's handler in front of the engine.
	guard *guard
	// http handles the operator's requests; nil for an adapter that connects
	// to the operator instead.
	http http.Handler
	// cancel ends Run, and done closes when it has returned.
	cancel context.CancelFunc
	done   chan struct{}
}

// ended reports whether the adapter's Run has returned.
func (a *running) ended() bool {
	select {
	case <-a.done:
		return true
	default:
		return false
	}
}

// poll asks the source for the adapters until ctx ends.
func (r *Role) poll(ctx context.Context) {
	defer close(r.polled)
	tick := time.NewTicker(r.o.Poll)
	defer tick.Stop()
	for {
		r.reload(ctx)
		select {
		case <-ctx.Done():
			return
		case <-tick.C:
		}
	}
}

// reload asks the source once and makes the running adapters match it.
func (r *Role) reload(ctx context.Context) {
	asking, cancel := context.WithTimeout(ctx, r.o.Poll)
	defer cancel()
	list, err := r.o.Adapters.Adapters(asking)
	if err != nil {
		if ctx.Err() == nil {
			r.log.ErrorContext(ctx, "the configured adapters could not be read; the running ones continue", slog.String("error", err.Error()))
		}
		return
	}
	wanted := make(map[string]Configured, len(list))
	for _, c := range list {
		if c.ID != "" && c.Adapter != nil {
			wanted[c.ID] = c
		}
	}
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.draining {
		return
	}
	r.loaded = true
	for id, a := range r.adapters {
		if _, ok := wanted[id]; !ok {
			a.cancel()
			delete(r.adapters, id)
			r.log.InfoContext(ctx, "adapter removed", slog.String("adapter", id))
		}
	}
	for id, c := range wanted {
		old := r.adapters[id]
		if old != nil && old.Adapter == c.Adapter && !old.ended() {
			continue
		}
		r.adapters[id] = r.start(ctx, c, old)
	}
}

// start runs an adapter in the background. One that takes the place of
// another connects only when the other has disconnected, because an operator
// may allow one connection per account.
func (r *Role) start(ctx context.Context, c Configured, old *running) *running {
	if c.Kind == "" {
		c.Kind = kindUnknown
	}
	budget := r.o.ResponseBudget
	if own := c.Adapter.Limits().Response; own > 0 && own < budget {
		budget = own
	}
	a := &running{Configured: c, guard: &guard{role: r, id: c.ID, kind: c.Kind, budget: budget}, done: make(chan struct{})}
	if s, ok := c.Adapter.(adapter.Served); ok {
		a.http = s.HTTPHandler(a.guard)
	}
	// The adapter outlives the polling, which Stop ends first.
	run, cancel := context.WithCancel(context.WithoutCancel(ctx))
	a.cancel = cancel
	if old != nil {
		old.cancel()
	}
	go func() {
		defer close(a.done)
		if old != nil {
			select {
			case <-old.done:
			case <-run.Done():
				return
			}
		}
		if err := runAdapter(run, c.Adapter, a.guard); err != nil && run.Err() == nil {
			r.log.ErrorContext(run, "an adapter stopped and is started again", slog.String("adapter", c.ID), slog.String("error", err.Error()))
		}
	}()
	r.log.InfoContext(ctx, "adapter started", slog.String("adapter", c.ID), slog.String("kind", c.Kind))
	return a
}

// errPanicked stands for a panic. The value is left out of it, because it can
// hold what a person typed.
var errPanicked = errors.New("ussd: a panic was stopped")

// runAdapter runs an adapter and turns a panic into an error, so that one
// operator's connection cannot take the others down.
func runAdapter(ctx context.Context, a adapter.Adapter, h adapter.Handler) (err error) {
	defer func() {
		if recover() != nil {
			err = errPanicked
		}
	}()
	return a.Run(ctx, h) //nolint:wrapcheck // logged by the caller with the adapter's ID
}
