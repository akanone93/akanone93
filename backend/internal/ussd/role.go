// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussd

import (
	"context"
	"crypto/tls"
	"errors"
	"fmt"
	"log/slog"
	"net"
	"net/http"
	"sync"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// defaultPoll is how often the role asks its source for changes.
const defaultPoll = 15 * time.Second

// Configured is an adapter the role runs.
type Configured struct {
	// ID is the adapter's ID, the last part of its path on the listener.
	ID string
	// Kind names the sort of adapter in metrics, such as "httpgw". It is one
	// of a few fixed words, never a name a customer chose.
	Kind string
	// Adapter is a pointer. The source returns the same one for as long as the
	// configuration is the same; another one replaces the running adapter.
	Adapter adapter.Adapter
}

// Source knows the configured adapters.
type Source interface {
	// Adapters returns all of them. The role asks again and again, so a
	// change takes effect without a restart. After an error the role keeps
	// the adapters it has.
	Adapters(ctx context.Context) ([]Configured, error)
}

// Options configures a Role.
type Options struct {
	// Listen is the address the operators' HTTP gateways call.
	Listen string
	// TLS is the listener's configuration; nil serves plain HTTP, which the
	// configuration allows only outside production.
	TLS *tls.Config
	// Handler answers the events of every adapter.
	Handler adapter.Handler
	// Adapters is the source of the adapters.
	Adapters Source
	// Poll is how often the source is asked; zero means 15 s.
	Poll time.Duration
	// DrainTimeout bounds Stop.
	DrainTimeout time.Duration
	// ResponseBudget is the deadline of every event and HTTP request; an
	// operator's profile can lower it for its adapter (USSD-019).
	ResponseBudget time.Duration
	// MaxBody bounds the body of an HTTP request.
	MaxBody int64
	// Probes serves GET /livez and /readyz in a process that has no other
	// listener; nil serves neither.
	Probes http.Handler
	// Log receives no personal data; nil discards.
	Log *slog.Logger
	// Registerer receives the metrics; nil uses a private registry.
	Registerer prometheus.Registerer
}

// Role runs the adapters and their listener. It is a component of the server
// and safe for concurrent use.
type Role struct {
	o       Options
	log     *slog.Logger
	metrics *metrics
	http    *http.Server

	// events counts the events that began before the role started to drain.
	// It grows only under mu while draining is false, so Stop can wait for it.
	events sync.WaitGroup

	mu       sync.Mutex
	draining bool
	// loaded says that the source has answered at least once.
	loaded   bool
	adapters map[string]*running
	ln       net.Listener
	// stopPolling ends the loop that asks the source, and polled closes when
	// it has ended; both are nil before Start.
	stopPolling context.CancelFunc
	polled      chan struct{}
}

// New builds a Role. It opens no socket and starts no adapter; call Start.
func New(o Options) (*Role, error) {
	if o.Handler == nil || o.Adapters == nil {
		return nil, errors.New("ussd: a handler and a source of adapters are required")
	}
	if o.DrainTimeout <= 0 || o.ResponseBudget <= 0 || o.MaxBody <= 0 {
		return nil, errors.New("ussd: the drain timeout, the response budget and the body limit must be greater than zero")
	}
	if o.Poll <= 0 {
		o.Poll = defaultPoll
	}
	if o.Log == nil {
		o.Log = slog.New(slog.DiscardHandler)
	}
	if o.Registerer == nil {
		o.Registerer = prometheus.NewRegistry()
	}
	m, err := newMetrics(o.Registerer)
	if err != nil {
		return nil, fmt.Errorf("ussd: %w", err)
	}
	r := &Role{o: o, log: o.Log, metrics: m, adapters: map[string]*running{}}
	r.http = &http.Server{
		Handler: r.routes(),
		// A gateway that sends slowly holds a connection no longer than one
		// that waits for its answer.
		ReadTimeout:       o.ResponseBudget,
		ReadHeaderTimeout: o.ResponseBudget,
		WriteTimeout:      2 * o.ResponseBudget,
		IdleTimeout:       2 * time.Minute,
		ErrorLog:          slog.NewLogLogger(o.Log.Handler(), slog.LevelDebug),
	}
	if o.TLS != nil {
		r.http.TLSConfig = o.TLS.Clone()
	}
	return r, nil
}

// Name identifies the role as a component of the process.
func (*Role) Name() string { return "ussd" }

// Start loads the adapters and listens. It returns once the socket is open.
// A source that does not answer yet is no failure: the role is not ready and
// asks again.
func (r *Role) Start(ctx context.Context) error {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.stopPolling != nil || r.draining {
		return errors.New("ussd: the role is already started or stopped")
	}
	var lc net.ListenConfig
	ln, err := lc.Listen(ctx, "tcp", r.o.Listen)
	if err != nil {
		return fmt.Errorf("ussd: %w", err)
	}
	r.ln = ln
	// The context of Start ends when the process is asked to stop, and the
	// running sessions are finished only then, in Stop.
	polling, cancel := context.WithCancel(context.WithoutCancel(ctx))
	r.stopPolling, r.polled = cancel, make(chan struct{})
	go r.poll(polling)
	go r.serve(ln)
	return nil
}

// serve runs the listener until Stop closes it.
func (r *Role) serve(ln net.Listener) {
	var err error
	if r.http.TLSConfig != nil {
		// The certificate is in TLSConfig, so the file names stay empty.
		err = r.http.ServeTLS(ln, "", "")
	} else {
		err = r.http.Serve(ln)
	}
	if err != nil && !errors.Is(err, http.ErrServerClosed) {
		r.log.Error("the listener of the gateways failed", slog.String("error", err.Error()))
	}
}

// Addr is the address the role listens on, or nil before Start.
func (r *Role) Addr() net.Addr {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.ln == nil {
		return nil
	}
	return r.ln.Addr()
}

// Ready reports whether the role can serve sessions: it is not stopping, it
// knows its adapters and, when there are any, at least one is connected.
func (r *Role) Ready(context.Context) error {
	r.mu.Lock()
	draining, loaded := r.draining, r.loaded
	adapters := make([]*running, 0, len(r.adapters))
	for _, a := range r.adapters {
		adapters = append(adapters, a)
	}
	r.mu.Unlock()
	switch {
	case draining:
		return errors.New("ussd: the role is stopping")
	case !loaded:
		return errors.New("ussd: the adapters are not loaded")
	case len(adapters) == 0:
		return nil
	}
	for _, a := range adapters {
		if !a.ended() && a.Adapter.Ready() == nil {
			return nil
		}
	}
	return fmt.Errorf("ussd: none of %d configured adapters is ready", len(adapters))
}

// Stop drains the role within the drain timeout. New sessions are refused at
// once; then the running events finish, the listener closes and the adapters
// disconnect, in this order, so that every running event can still be
// answered.
func (r *Role) Stop(ctx context.Context) error {
	ctx, cancel := context.WithTimeout(ctx, r.o.DrainTimeout)
	defer cancel()
	r.mu.Lock()
	r.draining = true
	stopPolling := r.stopPolling
	r.mu.Unlock()
	if stopPolling == nil {
		return nil
	}
	r.http.SetKeepAlivesEnabled(false)
	stopPolling()
	var errs []error
	if !within(ctx, func() { <-r.polled; r.events.Wait() }) {
		errs = append(errs, errors.New("ussd: events were still running when the drain timeout ended"))
	}
	if err := r.http.Shutdown(ctx); err != nil {
		_ = r.http.Close()
		errs = append(errs, fmt.Errorf("ussd: close the listener: %w", err))
	}
	r.mu.Lock()
	adapters := r.adapters
	r.adapters = map[string]*running{}
	r.mu.Unlock()
	for _, a := range adapters {
		a.cancel()
	}
	for id, a := range adapters {
		select {
		case <-a.done:
		case <-ctx.Done():
			errs = append(errs, fmt.Errorf("ussd: adapter %s did not stop within the drain timeout", id))
		}
	}
	return errors.Join(errs...)
}

// within reports whether f returned before ctx ended.
func within(ctx context.Context, f func()) bool {
	done := make(chan struct{})
	go func() {
		defer close(done)
		f()
	}()
	select {
	case <-done:
		return true
	case <-ctx.Done():
		return false
	}
}

// routes returns the handler of the listener.
func (r *Role) routes() http.Handler {
	bounded := httpx.MaxBytes(http.HandlerFunc(r.serveGateway), r.o.MaxBody)
	return http.HandlerFunc(func(w http.ResponseWriter, req *http.Request) {
		if r.o.Probes != nil && (req.URL.Path == "/livez" || req.URL.Path == "/readyz") {
			r.o.Probes.ServeHTTP(w, req)
			return
		}
		bounded.ServeHTTP(w, req)
	})
}
