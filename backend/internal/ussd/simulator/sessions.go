// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package simulator

import (
	"context"
	"crypto/rand"
	"sync"
	"time"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Sessions are the simulated sessions of one process. They are in its memory
// only: with several instances behind a load balancer a step that arrives at
// another one finds no session, and the person starts again.
//
// A person has one session, so that what an instance holds is bounded by the
// number of people. A new one replaces it.
type Sessions struct {
	now func() time.Time

	mu   sync.Mutex
	held map[string]*session
}

// session is a session with whom it belongs to.
type session struct {
	owner    string
	expires  time.Time
	lifetime time.Duration
	inputMax int

	// step lets one reply at a time through.
	step  sync.Mutex
	app   *App
	phone *Phone
}

// NewSessions returns an empty set; a nil clock is the real one.
func NewSessions(now func() time.Time) *Sessions {
	if now == nil {
		now = time.Now
	}
	return &Sessions{now: now, held: map[string]*session{}}
}

// Started is a new session: its first screen and when it ends unless
// somebody replies.
type Started struct {
	ID      string
	Screen  Screen
	Expires time.Time
}

// Start dials a project for an owner and ends the session they had.
func (s *Sessions) Start(ctx context.Context, owner string, p Project, dial string) (Started, error) {
	if p.Now == nil {
		p.Now = s.now
	}
	app, err := NewApp(p)
	if err != nil {
		return Started{}, err
	}
	set := app.project.Limits
	held := &session{
		owner: owner, app: app, phone: NewPhone(app), inputMax: int(set.Get(limits.UssdInputChars)),
		lifetime: time.Duration(set.Get(limits.UssdSessionLifetime)) * time.Millisecond,
	}
	if err := held.fits(dial); err != nil {
		return Started{}, err
	}
	if _, err := held.phone.Dial(ctx, dial); err != nil {
		return Started{}, err
	}
	out := Started{ID: rand.Text(), Screen: app.Screen(), Expires: s.now().Add(held.lifetime)}
	held.expires = out.Expires
	s.mu.Lock()
	defer s.mu.Unlock()
	s.sweep()
	for id, other := range s.held {
		if other.owner == owner {
			delete(s.held, id)
		}
	}
	if !out.Screen.End {
		s.held[out.ID] = held
	}
	return out, nil
}

// Project is what a session plays, under the same conditions as Step.
func (s *Sessions) Project(owner, id string) (Project, error) {
	held, err := s.find(owner, id)
	if err != nil {
		return Project{}, err
	}
	return held.app.project, nil
}

// Step answers the last screen of a session. A session of somebody else is
// as unknown as one that is over (PLX-4500).
func (s *Sessions) Step(ctx context.Context, owner, id, reply string) (Screen, time.Time, error) {
	held, err := s.find(owner, id)
	if err != nil {
		return Screen{}, time.Time{}, err
	}
	if err := held.fits(reply); err != nil {
		return Screen{}, time.Time{}, err
	}
	held.step.Lock()
	defer held.step.Unlock()
	if _, err := held.phone.Send(ctx, reply); err != nil {
		return Screen{}, time.Time{}, err
	}
	now := held.app.Screen()
	s.mu.Lock()
	defer s.mu.Unlock()
	held.expires = s.now().Add(held.lifetime)
	if now.End {
		delete(s.held, id)
	}
	return now, held.expires, nil
}

// End hangs up. Ending a session that is over succeeds.
func (s *Sessions) End(owner, id string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if held := s.held[id]; held != nil && held.owner == owner {
		delete(s.held, id)
	}
}

func (s *Sessions) find(owner, id string) (*session, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.sweep()
	held := s.held[id]
	if held == nil || held.owner != owner {
		return nil, plxerr.New(plxerr.TextSessionUnknown, "the simulated session is over or was never begun")
	}
	return held, nil
}

// sweep drops the sessions nobody replied to in time. The caller holds the
// lock.
func (s *Sessions) sweep() {
	now := s.now()
	for id, held := range s.held {
		if !held.expires.After(now) {
			delete(s.held, id)
		}
	}
}

// fits refuses a text no phone could send (USSD-017). The error does not
// repeat it.
func (h *session) fits(text string) error {
	if n := utf8.RuneCountInString(text); n > h.inputMax {
		return plxerr.New(plxerr.LimitExceeded, "a reply of %d characters is longer than %s allows, which is %d", n, limits.UssdInputChars, h.inputMax)
	}
	return nil
}
