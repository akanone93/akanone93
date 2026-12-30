// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussdbench_test

import (
	"context"
	"fmt"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
)

// A flood of dials meets an instance that has as much to do as it may. Those
// who began before finish their sessions, with the call to the backend and the
// PIN; of the flood a few get in and the others are told politely that the
// service is busy, at once and without a request to the backend.
//
// Verifies: USSD-040, NFR-052.
func TestAFloodOfDials_USSD_040(t *testing.T) {
	t.Parallel()
	const (
		people = 20
		flood  = 200
		most   = 4
	)
	u := newUpstream(0)
	// The backend does not answer the flood until everybody of it was either
	// turned away or is waiting for it.
	var settled sync.WaitGroup
	settled.Add(flood)
	open := make(chan struct{})
	u.gate = func() { settled.Done(); <-open }
	op := simulator(t, newHandler(t, instance{release: bankRelease(t), upstream: u, running: most}))

	type person struct {
		session string
		screen  string
	}
	running := make([]person, people)
	for i := range running {
		id, reply, err := op.Dial(t.Context(), fmt.Sprintf("+2519%08d", i), "*847#")
		if err != nil {
			t.Fatal(err)
		}
		running[i] = person{session: id, screen: reply.Text}
	}

	var busy, let atomic.Int64
	var dials sync.WaitGroup
	for i := range flood {
		dials.Go(func() {
			ctx := context.WithValue(t.Context(), gated{}, &sync.Once{})
			_, reply, err := op.Dial(ctx, fmt.Sprintf("+2517%08d", i), "*847#")
			switch {
			case err != nil:
				t.Error(err)
			case reply.End && strings.Contains(reply.Text, "busy"):
				busy.Add(1)
				settled.Done()
			case !reply.End && strings.Contains(reply.Text, "Add"):
				let.Add(1)
			default:
				t.Errorf("a dial of the flood was answered with\n%s", reply.Text)
			}
		})
	}
	settled.Wait()

	// The instance is as full as it gets, and those who are in go on.
	var steps sync.WaitGroup
	for _, p := range running {
		steps.Go(func() {
			add, err := option(p.screen, "Add")
			if err != nil {
				t.Error(err)
				return
			}
			for _, x := range []struct{ text, want string }{{add, "To confirm"}, {pin, "It is done"}} {
				if reply, err := op.Send(t.Context(), p.session, x.text); err != nil || !strings.Contains(reply.Text, x.want) {
					t.Errorf("a running session did not go on to %q (%v):\n%s", x.want, err, reply.Text)
					return
				}
			}
		})
	}
	steps.Wait()
	close(open)
	dials.Wait()
	if n := let.Load(); n < 1 || n > most || busy.Load() != flood-n {
		t.Errorf("%d dials were let in and %d turned away, want at most %d of %d in", n, busy.Load(), most, flood)
	}
	if effects, requests := u.counts(); effects != people || requests != people {
		t.Errorf("the backend did %d things for %d requests, want %d", effects, requests, people)
	}
}
