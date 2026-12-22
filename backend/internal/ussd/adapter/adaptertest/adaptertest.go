// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package adaptertest is the contract every adapter passes (ADR-0129). An
// adapter's own test supplies a Client that speaks as its operator does.
package adaptertest

import (
	"context"
	"errors"
	"sync"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// The person the suite plays.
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
	t.Run("session", func(t *testing.T) {
		t.Parallel()
		h := &Handler{}
		_, c := factory(t, h)
		begin := c.Do(t, Step{Kind: adapter.EventBegin})
		next := c.Do(t, Step{Kind: adapter.EventContinue, Replies: []string{"1"}, Unknown: true})
		again := c.Do(t, Step{Kind: adapter.EventContinue, Replies: []string{"1"}, Repeat: true})
		end := c.Do(t, Step{Kind: adapter.EventContinue, Replies: []string{"1", "bye"}})
		if begin.End || next.End || again != next || next.Text != "got 1" || !end.End {
			t.Fatalf("screens: %+v %+v %+v %+v", begin, next, again, end)
		}
		got := h.Events()
		if len(got) != 4 {
			t.Fatalf("got %d events", len(got))
		}
		first := got[0]
		if first.Kind != adapter.EventBegin || first.ShortCode != "847" || first.MSISDN != MSISDN || first.Session == "" || first.Adapter == "" {
			t.Errorf("the begin event is incomplete")
		}
		for _, e := range got[1:] {
			if e.Kind != adapter.EventContinue || e.Session != first.Session || e.MSISDN != MSISDN || e.ReceivedAt.IsZero() {
				t.Errorf("a continue event is incomplete")
			}
		}
	})
	for name, kind := range map[string]adapter.EventKind{"end": adapter.EventEnd, "abort": adapter.EventAbort} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			h := &Handler{}
			_, c := factory(t, h)
			if !c.Supports(kind) {
				t.Skip("the operator does not tell of this")
			}
			c.Do(t, Step{Kind: adapter.EventBegin})
			c.Do(t, Step{Kind: kind})
			got := h.Events()
			if len(got) != 2 || got[1].Kind != kind || got[1].Session != got[0].Session {
				t.Fatalf("the event did not arrive")
			}
		})
	}
	t.Run("capabilities", func(t *testing.T) {
		t.Parallel()
		a, _ := factory(t, &Handler{})
		ctx := context.Background()
		have := a.Capabilities()
		_, push := a.Push(ctx, adapter.Push{MSISDN: MSISDN, Text: "hello"})
		_, sms := a.SendSMS(ctx, adapter.SMS{ID: "1", MSISDN: MSISDN, Text: "hello"})
		_, swap := a.SIMSwap(ctx, MSISDN)
		for c, err := range map[adapter.Capability]error{
			adapter.CapabilityPush: push, adapter.CapabilitySMS: sms, adapter.CapabilitySIMSwap: swap,
		} {
			var coded *plxerr.Error
			missing := errors.As(err, &coded) && coded.Code == plxerr.AdapterCapabilityMissing
			if missing == have.Has(c) {
				t.Errorf("capability %d: declared %t, error %v", c, have.Has(c), err)
			}
		}
	})
}
