// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package adaptertest is the contract every adapter passes (ADR-0129). An
// adapter's own test supplies a Client that speaks as its operator does.
package adaptertest

import (
	"context"
	"sync"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// The person the suite plays in tests.
const (
	// MSISDN is a number of the form E.164 asks for.
	MSISDN = "+251911234567"
	// Code is what the person dials.
	Code = "*847#"
)

// Step is one thing that happens to a session.
type Step struct {
	Kind adapter.EventKind
	// Replies are all that was typed so far, the last one now.
	Replies []string
	// Unknown asks for fields the adapter does not map.
	Unknown bool
	// Repeat delivers the previous message once more.
	Repeat bool
}

// Client performs steps of one session as the operator does.
type Client interface {
	// Supports reports whether the operator tells of such events.
	Supports(k adapter.EventKind) bool
	// Do delivers the step and returns the screen the operator received.
	Do(t *testing.T, s Step) adapter.Reply
}

// Factory returns a new adapter and a client that reaches it, serving h.
type Factory func(t *testing.T, h adapter.Handler) (adapter.Adapter, Client)

// Handler records events and deliveries and answers each event with a screen
// that names what it got. A reply of "bye" ends the session.
type Handler struct {
	mu         sync.Mutex
	events     []adapter.Event
	deliveries []adapter.DeliveryReport
	// Err, when set, is returned instead of a screen.
	Err error
}

// HandleUSSD records the event.
func (h *Handler) HandleUSSD(_ context.Context, e adapter.Event) (adapter.Reply, error) {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.events = append(h.events, e)
	if h.Err != nil {
		return adapter.Reply{}, h.Err
	}
	return adapter.Reply{Text: "got " + e.Text, End: e.Text == "bye"}, nil
}

// HandleDelivery records the report.
func (h *Handler) HandleDelivery(_ context.Context, r adapter.DeliveryReport) error {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.deliveries = append(h.deliveries, r)
	return h.Err
}

// Events are the events so far.
func (h *Handler) Events() []adapter.Event {
	h.mu.Lock()
	defer h.mu.Unlock()
	return append([]adapter.Event(nil), h.events...)
}

// Deliveries are the reports so far.
func (h *Handler) Deliveries() []adapter.DeliveryReport {
	h.mu.Lock()
	defer h.mu.Unlock()
	return append([]adapter.DeliveryReport(nil), h.deliveries...)
}

// Run checks the contract.
func Run(t *testing.T, factory Factory) {
	t.Helper()
	for _, c := range Cases(Subject{MSISDN: MSISDN, Code: Code, Send: true}) {
		t.Run(c.Name, func(t *testing.T) {
			t.Parallel()
			c.Run(t, func(h *Handler) (adapter.Adapter, Operator, error) {
				a, cl := factory(t, h)
				return a, testOperator{t, cl}, nil
			})
		})
	}
}

// testOperator is a test's Client, whose failures end its test.
type testOperator struct {
	t *testing.T
	Client
}

// Do delivers the step.
func (o testOperator) Do(s Step) (adapter.Reply, error) { return o.Client.Do(o.t, s), nil }
