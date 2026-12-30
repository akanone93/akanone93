// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussd

import (
	"context"
	"errors"
	"log/slog"
	"net/http"
	"runtime/debug"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// gatewayPrefix is the path under which the HTTP adapters are mounted, each
// under its ID.
const gatewayPrefix = "/ussd/v1/gateways/"

// busyText ends a new session while the role is stopping. The person dials
// again and reaches another instance.
const busyText = "Service busy. Please try again."

// guard stands between an adapter and the engine.
type guard struct {
	role     *Role
	id, kind string
	budget   time.Duration
}

var _ adapter.Handler = (*guard)(nil)

// HandleUSSD passes an event on within the budget. The adapter ends the
// session with its neutral text when this returns an error.
func (g *guard) HandleUSSD(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	var reply adapter.Reply
	draining, err := g.run(ctx, func(ctx context.Context, draining bool) (err error) {
		if draining && e.Kind == adapter.EventBegin {
			reply = adapter.Reply{Text: busyText, End: true}
			return nil
		}
		reply, err = g.role.o.Handler.HandleUSSD(ctx, e)
		return err //nolint:wrapcheck // the engine's own error, with its code
	})
	if err != nil {
		return adapter.Reply{}, err
	}
	if draining && e.Kind == adapter.EventBegin {
		g.role.metrics.count(g.kind, outcomeBusy)
	} else {
		g.role.metrics.count(g.kind, outcomeAnswered)
	}
	return reply, nil
}

// HandleDelivery passes a delivery report on, under the same rules.
func (g *guard) HandleDelivery(ctx context.Context, d adapter.DeliveryReport) error {
	_, err := g.run(ctx, func(ctx context.Context, _ bool) error {
		return g.role.o.Handler.HandleDelivery(ctx, d) //nolint:wrapcheck // the engine's own error, with its code
	})
	if err == nil {
		g.role.metrics.count(g.kind, outcomeAnswered)
	}
	return err
}

// run calls f with the budget as its deadline, counts and logs its failure,
// and turns a panic into an error. It reports whether the role was stopping
// when the event arrived.
func (g *guard) run(ctx context.Context, f func(ctx context.Context, draining bool) error) (draining bool, err error) {
	r := g.role
	r.mu.Lock()
	draining = r.draining
	if !draining {
		r.events.Add(1)
		defer r.events.Done()
	}
	r.mu.Unlock()
	ctx, cancel := context.WithTimeout(ctx, g.budget)
	defer cancel()
	defer func() {
		if recover() != nil {
			r.log.ErrorContext(ctx, "an event caused a panic", slog.String("adapter", g.id), slog.String("stack", string(debug.Stack())))
			err = errPanicked
		}
		if err == nil {
			return
		}
		outcome := outcomeFailed
		if errors.Is(ctx.Err(), context.DeadlineExceeded) {
			outcome = outcomeTimeout
		}
		r.metrics.count(g.kind, outcome)
		r.log.ErrorContext(ctx, "an event was not answered", slog.String("adapter", g.id), slog.String("outcome", outcome), slog.String("error", err.Error()))
	}()
	return draining, f(ctx, draining)
}

// serveGateway passes a request to the adapter its path names. The adapter
// sees the path below its own. Until the adapters are loaded every ID is
// unknown, which an operator must not take for a wrong address.
func (r *Role) serveGateway(w http.ResponseWriter, req *http.Request) {
	rest, ok := strings.CutPrefix(req.URL.Path, gatewayPrefix)
	id, below, _ := strings.Cut(rest, "/")
	r.mu.Lock()
	a, loaded := r.adapters[id], r.loaded
	r.mu.Unlock()
	if !ok || a == nil || a.http == nil {
		r.metrics.count(kindUnknown, outcomeUnknown)
		status := http.StatusNotFound
		if !loaded {
			status = http.StatusServiceUnavailable
		}
		w.WriteHeader(status)
		return
	}
	ctx, cancel := context.WithTimeout(req.Context(), a.guard.budget)
	defer cancel()
	own := req.WithContext(ctx)
	target := *req.URL
	target.Path, target.RawPath = "/"+below, ""
	own.URL = &target
	answer := &recorder{ResponseWriter: w}
	defer func() {
		if recover() != nil {
			r.metrics.count(a.Kind, outcomeFailed)
			r.log.ErrorContext(ctx, "an adapter caused a panic", slog.String("adapter", id), slog.String("stack", string(debug.Stack())))
			if answer.status == 0 {
				w.WriteHeader(http.StatusInternalServerError)
			}
			return
		}
		if answer.status >= http.StatusBadRequest && answer.status < http.StatusInternalServerError {
			r.metrics.count(a.Kind, outcomeRefused)
		}
	}()
	a.http.ServeHTTP(answer, own)
}

// recorder remembers the status of an answer.
type recorder struct {
	http.ResponseWriter

	status int
}

// WriteHeader records the first status.
func (w *recorder) WriteHeader(status int) {
	if w.status == 0 {
		w.status = status
	}
	w.ResponseWriter.WriteHeader(status)
}

// Write sends 200 when the adapter set no status.
func (w *recorder) Write(b []byte) (int, error) {
	if w.status == 0 {
		w.status = http.StatusOK
	}
	return w.ResponseWriter.Write(b) //nolint:wrapcheck // a transparent writer
}

// Unwrap lets http.ResponseController reach the connection.
func (w *recorder) Unwrap() http.ResponseWriter { return w.ResponseWriter }
