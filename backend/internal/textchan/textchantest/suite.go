// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchantest

import (
	"context"
	"strings"
	"sync/atomic"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// Setup is what the suite runs with.
type Setup struct {
	Channel textchan.Channel
	Budget  textchan.Budget
	// Executor runs the app of the conversation; nil is the scripted App.
	Executor textchan.Executor
	// Hosts serves the executor; nil gives it none.
	Hosts textchan.HostFactory
	// NewCache returns the cache of one test; nil is one in memory.
	NewCache func(t *testing.T) textchan.Cache
	Start    textchan.StartOptions
	// Conversation is a session from its first screen to its last. No reply
	// is the same as the one before it: without numbers that is a repeated
	// delivery (CHN-014).
	Conversation []Exchange
}

// Exchange is a reply and what the person sees then.
type Exchange struct {
	// Sent is empty for the first exchange, which begins the session.
	Sent string
	// Want is part of the text.
	Want string
}

// Run is the session suite. It says nothing of how a channel looks or what
// an app does, so every channel and executor runs it unchanged (CHN-028).
func Run(t *testing.T, s Setup) {
	t.Helper()
	if s.Executor == nil {
		s.Executor = &App{}
	}
	if s.NewCache == nil {
		s.NewCache = func(*testing.T) textchan.Cache { return cache.NewMemory(nil) }
	}
	t.Run("a session goes from begin to end", func(t *testing.T) {
		t.Parallel()
		s.converse(t, 1, 1, true)
	})
	t.Run("every step on another instance, every delivery twice", func(t *testing.T) {
		t.Parallel()
		s.converse(t, 3, 2, true)
	})
	t.Run("deliveries without numbers", func(t *testing.T) {
		t.Parallel()
		s.converse(t, 2, 2, false)
	})
	t.Run("a session that ended does not go on", func(t *testing.T) {
		t.Parallel()
		for _, kind := range []textchan.Kind{textchan.End, textchan.Abort} {
			e := s.engines(t, 1)[0]
			see(t, e, s.contact(0, true), s.Conversation[0])
			if _, err := e.Handle(t.Context(), textchan.Contact{Kind: kind, Session: "s", Organization: "o", App: "a", Environment: "e", Person: "p"}); err != nil {
				t.Fatalf("%s: %v", kind, err)
			}
			unknown(t, e, s.contact(1, true))
		}
	})
	t.Run("a session is of one app and environment", func(t *testing.T) {
		t.Parallel()
		e := s.engines(t, 1)[0]
		see(t, e, s.contact(0, true), s.Conversation[0])
		for _, change := range []func(*textchan.Contact){
			func(c *textchan.Contact) { c.Organization = "o2" },
			func(c *textchan.Contact) { c.App = "a2" },
			func(c *textchan.Contact) { c.Environment = "e2" },
			func(c *textchan.Contact) { c.Session = "s2" },
			func(c *textchan.Contact) { c.Person = "p2" },
		} {
			c := s.contact(1, true)
			change(&c)
			unknown(t, e, c)
		}
		see(t, e, s.contact(1, true), s.Conversation[1])
	})
}

// contact is the i-th delivery of the conversation.
func (s Setup) contact(i int, numbered bool) textchan.Contact {
	c := textchan.Contact{
		Kind: textchan.Step, Session: "s", Organization: "o", App: "a", Environment: "e", Person: "p",
		Sent: s.Conversation[i].Sent, Budget: s.Budget,
	}
	if i == 0 {
		c.Kind, c.Start = textchan.Begin, s.Start
	}
	if numbered {
		c.Sequence = uint64(i) + 1 //nolint:gosec // an index
	}
	return c
}

// engines returns instances that share nothing but the cache.
func (s Setup) engines(t *testing.T, n int) []*textchan.Engine {
	t.Helper()
	shared := s.NewCache(t)
	out := make([]*textchan.Engine, n)
	for i := range out {
		out[i] = NewEngine(t, textchan.Options{Channel: s.Channel, Executor: s.Executor, Hosts: s.Hosts, Cache: shared})
	}
	return out
}

// converse has the whole conversation, each delivery several times and each
// on the next instance.
func (s Setup) converse(t *testing.T, instances, deliveries int, numbered bool) {
	t.Helper()
	opened := &counter{Executor: s.Executor}
	s.Executor = opened
	engines := s.engines(t, instances)
	turn := 0
	for i, want := range s.Conversation {
		var first textchan.Text
		for d := range deliveries {
			got := see(t, engines[turn%instances], s.contact(i, numbered), want)
			turn++
			if d == 0 {
				first = got
			} else if got != first {
				t.Fatalf("exchange %d: the repeated delivery got another text", i)
			}
			if got.End != (i == len(s.Conversation)-1) {
				t.Fatalf("exchange %d: End is %v", i, got.End)
			}
		}
	}
	if n := int(opened.n.Load()); n != len(s.Conversation) {
		t.Fatalf("%d runs for %d exchanges (CHN-014)", n, len(s.Conversation))
	}
	c := s.contact(len(s.Conversation)-1, numbered)
	c.Sent += "0"
	if numbered {
		c.Sequence++
	}
	unknown(t, engines[0], c)
}

// see makes a delivery and checks its text.
func see(t *testing.T, e *textchan.Engine, c textchan.Contact, want Exchange) textchan.Text {
	t.Helper()
	got, err := e.Handle(t.Context(), c)
	if err != nil {
		t.Fatalf("%s of %q: %v", c.Kind, want.Want, err)
	}
	if !strings.Contains(got.Body, want.Want) {
		t.Fatalf("%s: got %q, want %q in it", c.Kind, got.Body, want.Want)
	}
	return got
}

// unknown checks that a delivery finds no session.
func unknown(t *testing.T, e *textchan.Engine, c textchan.Contact) {
	t.Helper()
	got, err := e.Handle(t.Context(), c)
	if code, _ := plxerr.CodeOf(err); code != plxerr.TextSessionUnknown || !got.End || got.Body == "" {
		t.Fatalf("got %q, %v, want the end of an unknown session", got.Body, err)
	}
}

// counter counts the runs an executor opens.
type counter struct {
	textchan.Executor
	n atomic.Int32
}

func (c *counter) Start(ctx context.Context, app, environment string, o textchan.StartOptions, h textrt.Host) (textchan.Run, error) {
	c.n.Add(1)
	return c.Executor.Start(ctx, app, environment, o, h) //nolint:wrapcheck // it only counts
}

func (c *counter) Resume(ctx context.Context, app, environment string, snapshot []byte, h textrt.Host) (textchan.Run, error) {
	c.n.Add(1)
	return c.Executor.Resume(ctx, app, environment, snapshot, h) //nolint:wrapcheck // it only counts
}
