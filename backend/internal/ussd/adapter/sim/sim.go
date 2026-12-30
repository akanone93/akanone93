// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package sim is an operator inside the process, with every capability, for
// tests, the simulator and the CLI. It plays both sides: Dial, Send and Hang
// are what a person does, and it records what the server sends to people.
package sim

import (
	"context"
	"errors"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

var errNotConnected = errors.New("sim: no handler is attached")

type session struct {
	msisdn   string
	sequence uint64
}

// Adapter is the simulated operator. It is safe for concurrent use.
type Adapter struct {
	id  string
	now func() time.Time

	mu       sync.Mutex
	handler  adapter.Handler
	sessions map[string]*session
	next     int
	pushes   []adapter.Push
	messages []adapter.SMS
	swaps    map[string]adapter.SIMSwap
	delay    time.Duration
}

var _ adapter.Adapter = (*Adapter)(nil)

// New returns a simulated operator.
func New(cfg adapter.Config) *Adapter {
	now := cfg.Now
	if now == nil {
		now = time.Now
	}
	return &Adapter{id: cfg.ID, now: now, sessions: map[string]*session{}, swaps: map[string]adapter.SIMSwap{}}
}

// Capabilities are all of them.
func (*Adapter) Capabilities() adapter.Capability {
	return adapter.CapabilityPush | adapter.CapabilitySMS | adapter.CapabilityDeliveryReports |
		adapter.CapabilitySIMSwap | adapter.CapabilityUCS2
}

// Limits are the registry's.
func (*Adapter) Limits() adapter.Limits { return adapter.Limits{} }

// Attach sets the handler without waiting in Run.
func (a *Adapter) Attach(h adapter.Handler) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.handler = h
}

// Run serves h until ctx ends.
func (a *Adapter) Run(ctx context.Context, h adapter.Handler) error {
	a.Attach(h)
	<-ctx.Done()
	a.Attach(nil)
	return nil
}

// Ready reports whether a handler is attached.
func (a *Adapter) Ready() error {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.handler == nil {
		return errNotConnected
	}
	return nil
}

// SetDelay makes every message take d to arrive, to test deadlines.
func (a *Adapter) SetDelay(d time.Duration) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.delay = d
}

// open starts a session and returns its ID. The caller holds the lock.
func (a *Adapter) open(msisdn string) string {
	a.next++
	id := "sim-" + strconv.Itoa(a.next)
	a.sessions[id] = &session{msisdn: msisdn}
	return id
}

// Dial is a person dialling code, such as "*847*1#".
func (a *Adapter) Dial(ctx context.Context, msisdn, code string) (string, adapter.Reply, error) {
	a.mu.Lock()
	id := a.open(msisdn)
	a.mu.Unlock()
	short, sub, _ := strings.Cut(strings.TrimSuffix(strings.TrimPrefix(code, "*"), "#"), "*")
	reply, err := a.deliver(ctx, id, adapter.Event{Kind: adapter.EventBegin, Text: code, ShortCode: short, SubCode: sub})
	return id, reply, err
}

// Send is a person answering the last screen.
func (a *Adapter) Send(ctx context.Context, id, text string) (adapter.Reply, error) {
	return a.deliver(ctx, id, adapter.Event{Kind: adapter.EventContinue, Text: text})
}

// Hang is a person ending the session.
func (a *Adapter) Hang(ctx context.Context, id string) error {
	_, err := a.deliver(ctx, id, adapter.Event{Kind: adapter.EventEnd})
	return err
}

// Abort is the network losing the session.
func (a *Adapter) Abort(ctx context.Context, id string) error {
	_, err := a.deliver(ctx, id, adapter.Event{Kind: adapter.EventAbort})
	return err
}

// deliver gives an event of an open session to the handler and closes the
// session when it is over.
func (a *Adapter) deliver(ctx context.Context, id string, e adapter.Event) (adapter.Reply, error) {
	a.mu.Lock()
	s, h, delay := a.sessions[id], a.handler, a.delay
	if s == nil || h == nil {
		a.mu.Unlock()
		if h == nil {
			return adapter.Reply{}, errNotConnected
		}
		return adapter.Reply{}, plxerr.New(plxerr.InvalidFormat, "there is no such session")
	}
	s.sequence++
	e.Adapter, e.Session, e.MSISDN, e.Sequence = a.id, id, s.msisdn, s.sequence
	a.mu.Unlock()
	if delay > 0 {
		select {
		case <-time.After(delay):
		case <-ctx.Done():
			return adapter.Reply{}, ctx.Err() //nolint:wrapcheck // the end of the context
		}
	}
	e.ReceivedAt = a.now()
	reply, err := h.HandleUSSD(ctx, e)
	if reply.End || e.Kind == adapter.EventEnd || e.Kind == adapter.EventAbort {
		a.mu.Lock()
		delete(a.sessions, id)
		a.mu.Unlock()
	}
	return reply, err //nolint:wrapcheck // the handler's own error
}

// Push records the push and opens a session when the person can answer.
func (a *Adapter) Push(_ context.Context, p adapter.Push) (string, error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.pushes = append(a.pushes, p)
	id := a.open(p.MSISDN)
	if !p.Reply {
		delete(a.sessions, id)
	}
	return id, nil
}

// SendSMS records the message.
func (a *Adapter) SendSMS(_ context.Context, m adapter.SMS) (string, error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.messages = append(a.messages, m)
	return "sim-sms-" + strconv.Itoa(len(a.messages)), nil
}

// Report sends a delivery report of a message.
func (a *Adapter) Report(ctx context.Context, providerID string, state adapter.DeliveryState) error {
	a.mu.Lock()
	h := a.handler
	a.mu.Unlock()
	if h == nil {
		return errNotConnected
	}
	return h.HandleDelivery(ctx, adapter.DeliveryReport{Adapter: a.id, ProviderID: providerID, State: state, At: a.now()}) //nolint:wrapcheck // the handler's own error
}

// SetSIMSwap sets the answer about a number.
func (a *Adapter) SetSIMSwap(msisdn string, s adapter.SIMSwap) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.swaps[msisdn] = s
}

// SIMSwap returns what was set, and unknown for other numbers.
func (a *Adapter) SIMSwap(_ context.Context, msisdn string) (adapter.SIMSwap, error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.swaps[msisdn], nil
}

// Pushes are the pushes so far.
func (a *Adapter) Pushes() []adapter.Push {
	a.mu.Lock()
	defer a.mu.Unlock()
	return slices.Clone(a.pushes)
}

// Messages are the messages sent so far.
func (a *Adapter) Messages() []adapter.SMS {
	a.mu.Lock()
	defer a.mu.Unlock()
	return slices.Clone(a.messages)
}
