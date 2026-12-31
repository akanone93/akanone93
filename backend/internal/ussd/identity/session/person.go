// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"context"
	"encoding/json"
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// Person is what the institution says about the number.
type Person struct {
	hidden

	// Known says that the number belongs to a customer. It is false as well when
	// the institution did not answer.
	Known bool
	// UserID is the end-user ID, which also places the person in rollouts
	// (CHN-023).
	UserID  string
	Consent delegate.Consent
	// Locale is the language the customer prefers, or empty.
	Locale string
}

// userContext is `user.*` as JSON values (CHN-021).
type userContext struct {
	hidden

	values map[string]json.RawMessage
}

// Identify asks the institution who calls, at the start of a session. It sends no
// secret. An institution that does not answer in time leaves the person unknown,
// because a menu that opens for a stranger is worth more than none (USSD-020).
func (i *Identity) Identify(ctx context.Context) Person {
	ctx, cancel := context.WithTimeout(ctx, i.deps.IdentifyWait)
	defer cancel()
	found, err := i.deps.Delegate.Identify(ctx, i.caller())
	if err != nil {
		i.warn(ctx, "the institution did not say who calls", err)
		found = delegate.Identified{}
	}
	if found.Consent == "" {
		found.Consent = delegate.ConsentUnknown
	}
	i.mu.Lock()
	defer i.mu.Unlock()
	i.state.Sealing = found.Sealing
	i.state.Known, i.state.UserID, i.state.Consent = found.Known, found.UserID, found.Consent
	i.user.values = found.User
	return Person{Known: found.Known, UserID: found.UserID, Consent: found.Consent, Locale: found.Locale}
}

// Identified is the person as the runtime sees them. The user context is there in
// the step that asked the institution; later steps have it in their snapshot.
func (i *Identity) Identified() textrt.Identity {
	i.mu.Lock()
	defer i.mu.Unlock()
	return textrt.Identity{Authenticated: i.state.signedIn(i.deps.Now()), User: i.user.values}
}

// UserID is the institution's identifier of the person, or empty for somebody it
// does not know.
func (i *Identity) UserID() string {
	i.mu.Lock()
	defer i.mu.Unlock()
	return i.state.UserID
}

// Consent is what the person has said about the use of their data. Telemetry that
// needs consent is sent only when it is granted (CHN-021, SEC-161).
func (i *Identity) Consent() delegate.Consent {
	i.mu.Lock()
	defer i.mu.Unlock()
	if i.state.Consent == "" {
		return delegate.ConsentUnknown
	}
	return i.state.Consent
}

// SetConsent gives the person's answer to the institution, which keeps it for them.
// The answer counts from here on only if it was stored there: otherwise the next
// session would not know it.
func (i *Identity) SetConsent(ctx context.Context, granted bool) error {
	if err := i.deps.Delegate.SetConsent(ctx, i.caller(), granted); err != nil {
		return fmt.Errorf("session: store the consent: %w", err)
	}
	i.mu.Lock()
	defer i.mu.Unlock()
	i.state.Consent = delegate.ConsentRefused
	if granted {
		i.state.Consent = delegate.ConsentGranted
	}
	return nil
}

// warn logs a failure that changes nothing for the person. Only the code is
// written: what an error of somebody else says is not under this package's control.
func (i *Identity) warn(ctx context.Context, message string, err error) {
	i.deps.Logger.WarnContext(ctx, message, "session", i.scope.Session, "app", i.scope.App, "code", codeOf(err))
}

func codeOf(err error) string {
	if code, ok := plxerr.CodeOf(err); ok {
		return code.String()
	}
	return "none"
}
