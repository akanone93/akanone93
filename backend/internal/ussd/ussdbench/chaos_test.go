// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussdbench_test

import (
	"context"
	"errors"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

var errDead = errors.New("the instance is gone")

// instanceCache is the shared cache as one instance reaches it: once the
// instance is dead it reads and writes nothing, as a process that was killed.
type instanceCache struct {
	shared textchan.Cache
	dead   atomic.Bool
}

func (c *instanceCache) alive() error {
	if c.dead.Load() {
		return errDead
	}
	return nil
}

func (c *instanceCache) Get(ctx context.Context, key string) ([]byte, bool, error) {
	if err := c.alive(); err != nil {
		return nil, false, err
	}
	return c.shared.Get(ctx, key)
}

func (c *instanceCache) Set(ctx context.Context, key string, v []byte, ttl time.Duration) error {
	if err := c.alive(); err != nil {
		return err
	}
	return c.shared.Set(ctx, key, v, ttl)
}

func (c *instanceCache) SetNX(ctx context.Context, key string, v []byte, ttl time.Duration) (bool, error) {
	if err := c.alive(); err != nil {
		return false, err
	}
	return c.shared.SetNX(ctx, key, v, ttl)
}

func (c *instanceCache) Increment(ctx context.Context, key string, ttl time.Duration) (int64, error) {
	if err := c.alive(); err != nil {
		return 0, err
	}
	return c.shared.Increment(ctx, key, ttl)
}

func (c *instanceCache) Delete(ctx context.Context, key string) error {
	if err := c.alive(); err != nil {
		return err
	}
	return c.shared.Delete(ctx, key)
}

func (c *instanceCache) CompareAndSwap(ctx context.Context, key string, old, v []byte, ttl time.Duration) (bool, error) {
	if err := c.alive(); err != nil {
		return false, err
	}
	return c.shared.CompareAndSwap(ctx, key, old, v, ttl)
}

func (c *instanceCache) CompareAndDelete(ctx context.Context, key string, old []byte) (bool, error) {
	if err := c.alive(); err != nil {
		return false, err
	}
	return c.shared.CompareAndDelete(ctx, key, old)
}

func (c *instanceCache) Ping(context.Context) error { return c.alive() }
func (*instanceCache) Close() error                 { return nil }

// skewed is a clock that a test moves past a lifetime.
type skewed struct{ ahead atomic.Int64 }

func (s *skewed) now() time.Time { return time.Now().Add(time.Duration(s.ahead.Load())) }

// An instance dies while it waits for the backend, which has done the work
// already. The gateway delivers the reply again, to the other instance, once
// the dead one's claim has run out: the session goes on from before the step,
// the step is run again with the same idempotency key, and the backend does
// it once.
//
// Verifies: NFR-054.
func TestAnInstanceDiesInAStep_NFR_054(t *testing.T) {
	t.Parallel()
	rel := bankRelease(t)
	clock := &skewed{}
	shared := cache.NewMemory(clock.now)
	u := newUpstream(0)

	// The first instance's call never comes back.
	arrived, release := make(chan struct{}), make(chan struct{})
	var once sync.Once
	stall := func() {
		once.Do(func() { close(arrived) })
		<-release
	}
	doomed := &instanceCache{shared: shared}
	first := newHandler(t, textchan.Options{Executor: executor(t, rel), Hosts: hosts{upstream: u, stall: stall}, Cache: doomed, Now: clock.now})
	second := newHandler(t, textchan.Options{Executor: executor(t, rel), Hosts: hosts{upstream: u}, Cache: &instanceCache{shared: shared}, Now: clock.now})
	// The engines are drained when the test ends, so the call must return
	// before that: cleanups run last first.
	var freed sync.Once
	free := func() { freed.Do(func() { close(release) }) }
	t.Cleanup(free)

	event := func(kind adapter.EventKind, sequence uint64, text string) adapter.Event {
		return adapter.Event{Kind: kind, Session: "s1", Sequence: sequence, MSISDN: "+251900000001", Text: text}
	}
	ask := func(h handler, e adapter.Event) string {
		t.Helper()
		r, err := h.HandleUSSD(t.Context(), e)
		if err != nil {
			t.Fatal(err)
		}
		return r.Text
	}
	menu := ask(first, event(adapter.EventBegin, 1, ""))
	add, err := option(menu, "Add")
	if err != nil {
		t.Fatal(err)
	}
	lost := make(chan struct{})
	go func() {
		defer close(lost)
		_, _ = first.HandleUSSD(t.Context(), event(adapter.EventContinue, 2, add))
	}()
	<-arrived
	doomed.dead.Store(true)
	// Past the claim, well within the session's lifetime.
	clock.ahead.Store(int64(time.Minute))

	if got := ask(second, event(adapter.EventContinue, 2, add)); !strings.Contains(got, "To confirm") {
		t.Fatalf("the step was lost:\n%s", got)
	}
	if got := ask(second, event(adapter.EventContinue, 3, pin)); !strings.Contains(got, "It is done") {
		t.Errorf("the session did not go on:\n%s", got)
	}
	if got := ask(second, event(adapter.EventContinue, 3, pin)); !strings.Contains(got, "It is done") {
		t.Errorf("a repeated delivery got another screen:\n%s", got)
	}
	// The dead instance's call returns at last and changes nothing.
	free()
	<-lost
	if effects, requests := u.counts(); effects != 1 || requests != 2 {
		t.Errorf("the backend did %d things for %d requests, want 1 for 2", effects, requests)
	}
}

var _ textrt.Host = (*host)(nil)
