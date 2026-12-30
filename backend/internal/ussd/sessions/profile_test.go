// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"errors"
	"sync"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// memory keeps the profiles of a test.
type memory struct {
	mu    sync.Mutex
	all   map[string]textrt.Profile
	users []string
	down  bool
}

func (m *memory) Load(_ context.Context, at profiles.Scope) (textrt.Profile, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.down {
		return textrt.Profile{}, errors.New("the database is away")
	}
	return m.all[at.App+at.Environment+at.Channel+at.Person], nil
}

func (m *memory) Save(_ context.Context, at profiles.Scope, p textrt.Profile) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.down {
		return errors.New("the database is away")
	}
	m.all[at.App+at.Environment+at.Channel+at.Person] = p
	m.users = append(m.users, at.User)
	return nil
}

// inTwoLanguages is a rig whose app asks for a language and for consent.
func inTwoLanguages(t *testing.T, change ...func(*sessions.Options)) (*rig, *memory) {
	t.Helper()
	kept := &memory{all: map[string]textrt.Profile{}}
	r := newRig(t, append(change, func(o *sessions.Options) { o.Parts.Profiles = kept })...)
	r.releases.all[1] = fixture{sequence: 1, locales: `["en", "am"]`, channel: `"consent": true, `}.release(t)
	return r, kept
}

// Verifies: USSD-018, CHN-021.
//
// The language and the consent are asked for at the first dial and
// remembered. A store that is away asks again and turns nobody away.
func TestChoicesAreAskedOnce_USSD_018(t *testing.T) {
	t.Parallel()
	r, kept := inTwoLanguages(t)
	r.dial("*847#").sees("English", "!My money")
	r.choose("English").sees("May we record")
	r.choose("No").sees("My money")
	r.dial("*847#").sees("My money")
	kept.down = true
	r.dial("*847#").sees("English")
	r.choose("English").choose("Yes").sees("My money")
}

// Verifies: CHN-021, CHN-018.
//
// The institution is told what its customer answered, and what it already
// knows is not asked for.
func TestTheInstitutionKeepsTheConsent_CHN_021(t *testing.T) {
	t.Parallel()
	bank, option := withInstitution(t)
	r, kept := inTwoLanguages(t, option)
	// The institution knows the language.
	r.dial("*847#").sees("May we record")
	r.choose("Yes").sees("My money")
	if got := bank.server.Consent(number); got != delegate.ConsentGranted {
		t.Errorf("the institution has the consent %q", got)
	}
	if len(kept.users) == 0 || kept.users[len(kept.users)-1] != "cust-8841" {
		t.Error("the profile is not kept for the institution's customer")
	}
	clear(kept.all)
	r.dial("*847#").sees("My money")
}
