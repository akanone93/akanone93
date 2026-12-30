// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package adaptertest

import (
	"context"
	"errors"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// The cases are written against these small interfaces, so that a test and a
// program that checks a live or sandbox provider run the same contract
// (CLI-011).

// R is what a case needs of its runner; *testing.T is one. Fatalf and Skip
// do not return.
type R interface {
	Helper()
	Errorf(format string, args ...any)
	Fatalf(format string, args ...any)
	Skip(args ...any)
}

// Operator performs steps of one session as the operator does.
type Operator interface {
	// Supports reports whether the operator tells of such events.
	Supports(k adapter.EventKind) bool
	// Do delivers the step and returns the screen the operator received.
	Do(s Step) (adapter.Reply, error)
}

// Open returns a new adapter and an operator that reaches it, serving h.
type Open func(h *Handler) (adapter.Adapter, Operator, error)

// Subject is who the cases play, and how far they may go.
type Subject struct {
	// MSISDN is the test number and Code what it dials.
	MSISDN, Code string
	// NoRepeat leaves out the repeated message, which a person cannot send.
	NoRepeat bool
	// Send lets the capability case make the calls the connection declares,
	// which reach the test number.
	Send bool
	// Strict fails a declared call that returns an error.
	Strict bool
}

// Case is one part of the contract. Its failures name no number.
type Case struct {
	Name string
	Run  func(r R, open Open)
}

// Cases are the contract of every adapter.
func Cases(s Subject) []Case {
	return []Case{
		{Name: "session", Run: s.session},
		{Name: "end", Run: s.ending(adapter.EventEnd)},
		{Name: "abort", Run: s.ending(adapter.EventAbort)},
		{Name: "capabilities", Run: s.capabilities},
	}
}

func start(r R, open Open, h *Handler) (adapter.Adapter, Operator) {
	r.Helper()
	a, o, err := open(h)
	if err != nil {
		r.Fatalf("the connection could not be opened: %v", err)
	}
	return a, o
}

func do(r R, o Operator, step Step) adapter.Reply {
	r.Helper()
	reply, err := o.Do(step)
	if err != nil {
		r.Fatalf("the step did not happen: %v", err)
	}
	return reply
}

func (s Subject) session(r R, open Open) {
	r.Helper()
	h := &Handler{}
	_, o := start(r, open, h)
	begin := do(r, o, Step{Kind: adapter.EventBegin})
	next := do(r, o, Step{Kind: adapter.EventContinue, Replies: []string{"1"}, Unknown: true})
	again, want := next, 3
	if !s.NoRepeat {
		again, want = do(r, o, Step{Kind: adapter.EventContinue, Replies: []string{"1"}, Repeat: true}), 4
	}
	end := do(r, o, Step{Kind: adapter.EventContinue, Replies: []string{"1", "bye"}})
	if begin.End || next.End || again != next || next.Text != "got 1" || !end.End {
		r.Fatalf("screens: %+v %+v %+v %+v", begin, next, again, end)
	}
	got := h.Events()
	if len(got) != want {
		r.Fatalf("got %d events", len(got))
	}
	short, _, _ := strings.Cut(strings.TrimSuffix(strings.TrimPrefix(s.Code, "*"), "#"), "*")
	first := got[0]
	if first.Kind != adapter.EventBegin || first.ShortCode != short || first.MSISDN != s.MSISDN || first.Session == "" || first.Adapter == "" {
		r.Errorf("the begin event is incomplete")
	}
	for _, e := range got[1:] {
		if e.Kind != adapter.EventContinue || e.Session != first.Session || e.MSISDN != s.MSISDN || e.ReceivedAt.IsZero() {
			r.Errorf("a continue event is incomplete")
		}
	}
}

func (Subject) ending(kind adapter.EventKind) func(R, Open) {
	return func(r R, open Open) {
		r.Helper()
		h := &Handler{}
		_, o := start(r, open, h)
		if !o.Supports(kind) {
			r.Skip("the operator does not tell of this")
		}
		do(r, o, Step{Kind: adapter.EventBegin})
		do(r, o, Step{Kind: kind})
		got := h.Events()
		if len(got) != 2 || got[1].Kind != kind || got[1].Session != got[0].Session {
			r.Fatalf("the event did not arrive")
		}
	}
}

func (s Subject) capabilities(r R, open Open) {
	r.Helper()
	a, _ := start(r, open, &Handler{})
	ctx := context.Background()
	have := a.Capabilities()
	for _, c := range []struct {
		capability adapter.Capability
		call       func() error
	}{
		{adapter.CapabilityPush, func() error {
			_, err := a.Push(ctx, adapter.Push{MSISDN: s.MSISDN, Text: "hello"})
			return err //nolint:wrapcheck // the case reports it
		}},
		{adapter.CapabilitySMS, func() error {
			_, err := a.SendSMS(ctx, adapter.SMS{ID: "1", MSISDN: s.MSISDN, Text: "hello"})
			return err //nolint:wrapcheck // the case reports it
		}},
		{adapter.CapabilitySIMSwap, func() error {
			_, err := a.SIMSwap(ctx, s.MSISDN)
			return err //nolint:wrapcheck // the case reports it
		}},
	} {
		declared := have.Has(c.capability)
		if declared && !s.Send {
			continue
		}
		err := c.call()
		var coded *plxerr.Error
		missing := errors.As(err, &coded) && coded.Code == plxerr.AdapterCapabilityMissing
		if missing == declared {
			r.Errorf("capability %d: declared %t, answered as missing %t", c.capability, declared, missing)
		} else if declared && s.Strict && err != nil {
			code := plxerr.Code(0)
			if coded != nil {
				code = coded.Code
			}
			r.Errorf("capability %d: the call failed (PLX-%04d)", c.capability, code)
		}
	}
}
