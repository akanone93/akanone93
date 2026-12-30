// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// held is a rig with a clock that stands still and lower limits.
func held(t *testing.T, lower map[limits.Key]int64, change ...func(*sessions.Options)) (*rig, *time.Time) {
	t.Helper()
	now := time.Now().Truncate(time.Hour)
	set := limits.Defaults()
	for key, value := range lower {
		var err error
		if set, err = set.Tighten(key, limits.ScopeInstallation, value); err != nil {
			t.Fatal(err)
		}
	}
	return newRig(t, append([]func(*sessions.Options){func(o *sessions.Options) {
		o.Limits, o.Now = set, func() time.Time { return now }
	}}, change...)...), &now
}

// Verifies: USSD-040, USSD-038.
//
// A number begins so many sessions an hour with an app, over all instances.
// The next one ends at once, a session that is running goes on, and another
// app is not touched.
func TestTooManySessionsOfANumber_USSD_040(t *testing.T) {
	t.Parallel()
	r, now := held(t, map[limits.Key]int64{limits.UssdSessionsPerNumberPerHour: 2})
	r.twice = true
	r.routes.targets["849"] = routing.Target{Kind: routing.KindApp, App: routing.AppRef{Organization: "org", App: "other", Environment: "env"}}
	r.dial("*847#").sees("My money")
	r.dial("*847#").sees("My money")
	running := r.session
	r.twice = false
	r.dial("*847#").sees("too often").ends(true)
	r.dial("*849#").sees("My money")
	r.session = running
	r.types("1").sees("Birr 100")
	*now = now.Add(time.Hour)
	r.dial("*847#").sees("My money")
	if n := r.events("limited"); n != 1 {
		t.Errorf("%v events are limited, want 1", n)
	}
	r.silent(number)
}

// Verifies: USSD-040.
//
// A code takes so many requests a second, replies included. Above it new
// sessions end with a short message and running ones continue.
func TestTooManyRequestsOfACode_USSD_040(t *testing.T) {
	t.Parallel()
	r, now := held(t, map[limits.Key]int64{limits.UssdRequestsPerSecondPerCode: 2})
	r.dial("*847#").choose("My money").sees("Birr 100")
	running := r.session
	r.dial("*847#").sees("The service is busy.").ends(true)
	r.session = running
	r.types("1").sees("Sent 0 times")
	r.dial("*999#").sees("not in service")
	*now = now.Add(time.Second)
	r.dial("*847#").sees("My money")
	if n := r.events("overloaded"); n != 1 {
		t.Errorf("%v events are overloaded, want 1", n)
	}
}

// slow are releases that wait before they answer a new session.
type slow struct {
	*releases

	arrived chan struct{}
	release chan struct{}
}

func (s slow) For(ctx context.Context, ref release.Ref, who release.Caller) (*release.Serving, error) {
	s.arrived <- struct{}{}
	<-s.release
	return s.releases.For(ctx, ref, who)
}

// Verifies: USSD-040.
//
// While an instance answers as many events as it may, it turns new sessions
// away and answers the people who are in one.
func TestAnInstanceIsFull_USSD_040(t *testing.T) {
	t.Parallel()
	wait := slow{arrived: make(chan struct{}, 8), release: make(chan struct{})}
	r := newRig(t)
	r.dial("*847#").sees("My money")
	running := r.session

	full := newRig(t, func(o *sessions.Options) {
		wait.releases = r.releases
		o.MaxRunning, o.Cache, o.Routes, o.Releases = 1, r.cache, r.routes, wait
	})
	r.instances, r.registers = full.instances[:1], full.registers[:1]
	waiting := make(chan adapter.Reply)
	go func() {
		reply, _ := r.instances[0].HandleUSSD(context.WithoutCancel(t.Context()), adapter.Event{
			Kind: adapter.EventBegin, Adapter: "simulated", Session: "waits", MSISDN: "+251922334455", ShortCode: "847",
		})
		waiting <- reply
	}()
	<-wait.arrived
	r.dial("*847#").sees("The service is busy.").ends(true)
	r.session = running
	r.types("1").sees("Birr 100")
	close(wait.release)
	r.now = <-waiting
	r.sees("My money")
	if n := r.events("overloaded"); n != 1 {
		t.Errorf("%v events are overloaded, want 1", n)
	}
}
