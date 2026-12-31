// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// state is what the next step of the session needs.
type state struct {
	hidden

	Known   bool
	UserID  string
	Consent delegate.Consent
	// Token is empty when there is none or when it may not be used any more.
	// TokenUntil then says which: it is zero only when no PIN was verified.
	Token      string
	TokenUntil time.Time
	// SIM is the operator's answer, nil when it gave none yet.
	SIM *simAnswer
	// Sealing are the application's one-time values for the next secret.
	Sealing *delegate.Sealing
	// Used are the exceptions whose first use was audited.
	Used []string
}

// signedIn says whether the PIN that was verified still counts. It does as long as
// its token.
func (s *state) signedIn(now time.Time) bool {
	return s.Token != "" && now.Before(s.TokenUntil)
}

// stateVersion is the format of stored. A session lives for minutes, so a new
// format needs no migration: the person starts again.
const stateVersion = 1

// stored is the state as the sealer gets it. It has no guard against printing, so
// it lives only in the two functions below.
type stored struct {
	V          int              `json:"v"`
	Session    string           `json:"session"`
	Person     string           `json:"person"`
	Known      bool             `json:"known,omitempty"`
	UserID     string           `json:"userId,omitempty"`
	Consent    delegate.Consent `json:"consent,omitempty"`
	Token      string           `json:"token,omitempty"`
	TokenUntil time.Time        `json:"tokenUntil,omitzero"`
	SIM        *simAnswer       `json:"sim,omitempty"`
	Used       []string         `json:"used,omitempty"`

	Sealing *delegate.Sealing `json:"sealing,omitempty"`
}

// State returns the state sealed, for the caller to keep with the session's own
// (CHN-012). Without the session key nothing can be read from it.
func (i *Identity) State() ([]byte, error) {
	i.mu.Lock()
	s := i.state
	plain, err := json.Marshal(stored{
		V: stateVersion, Session: i.scope.Session, Person: i.scope.NumberHash,
		Known: s.Known, UserID: s.UserID, Consent: s.Consent, Token: s.Token, TokenUntil: s.TokenUntil,
		SIM: s.SIM, Used: s.Used, Sealing: s.Sealing,
	})
	i.mu.Unlock()
	if err != nil {
		return nil, errors.New("session: the state has no JSON form")
	}
	defer clear(plain)
	sealed, err := i.deps.Sealer.Seal(plain)
	if err != nil {
		return nil, fmt.Errorf("session: seal the state: %w", err)
	}
	return sealed, nil
}

// Restore continues the session from what State returned, on any runtime. A state
// of another session or number is refused, and a token bound to another runtime's
// key is dropped, because this runtime could not prove that it may use it.
func (i *Identity) Restore(sealed []byte) error {
	plain, err := i.deps.Sealer.Open(sealed)
	if err != nil {
		return plxerr.Wrap(plxerr.TextSessionStateUnavailable, err, "the identity of the session could not be opened")
	}
	defer clear(plain)
	var s stored
	if json.Unmarshal(plain, &s) != nil || s.V != stateVersion {
		return plxerr.New(plxerr.TextSessionStateUnavailable, "the identity of the session is not readable")
	}
	if s.Session != i.scope.Session || s.Person != i.scope.NumberHash {
		return plxerr.New(plxerr.SessionTokenInvalid, "the identity belongs to another session")
	}
	if s.Token != "" {
		if _, err := i.claims(s.Token, i.deps.Now()); err != nil {
			s.Token = ""
		}
	}
	i.mu.Lock()
	defer i.mu.Unlock()
	i.state = &state{
		Known: s.Known, UserID: s.UserID, Consent: s.Consent, Token: s.Token, TokenUntil: s.TokenUntil,
		SIM: s.SIM, Used: slices.Clone(s.Used), Sealing: s.Sealing,
	}
	return nil
}
