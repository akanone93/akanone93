// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan

import (
	"context"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Kind is what a contact does to a session.
type Kind uint8

// The kinds of contacts.
const (
	// Begin opens a session.
	Begin Kind = iota + 1
	// Step is the person's reply to the last text.
	Step
	// End is a session the person or the network closed.
	End
	// Abort is a session that failed on the way to the person.
	Abort
)

// String names the kind.
func (k Kind) String() string {
	switch k {
	case Begin:
		return "begin"
	case Step:
		return "step"
	case End:
		return "end"
	case Abort:
		return "abort"
	}
	return "unknown"
}

// Contact is one delivery of a gateway.
type Contact struct {
	Kind Kind
	// Session is the gateway's ID of the session. It is unique for the
	// channel, the app and the environment while the session lives, so a
	// caller with several gateways puts the gateway's own name in front.
	Session                        string
	Organization, App, Environment string
	// Person is the keyed hash of who the person is. It is the same in every
	// session of the person with the app; empty when it is not known.
	Person string
	// Sequence tells a new delivery from a repeated one; zero when the
	// gateway numbers nothing.
	Sequence uint64
	// Sent is what the person typed, on Step. It may be a PIN.
	Sent string
	// Sealed is there in the place of Sent when the institution's own gateway
	// has taken a secret.
	Sealed *screen.Sealed
	// Start says what to open, on Begin. Its Locale is also the language of
	// the engine's own texts when the session is not known.
	Start  StartOptions
	Budget Budget
	// Limits are the limits in force for the app, which its administrators may
	// have lowered (LIM-002); the zero value is the engine's own.
	Limits limits.Set
	// Deadline is when the gateway stops waiting; zero for no other deadline
	// than the budgets.
	Deadline time.Time
}

// String describes the contact without what was typed or who typed it
// (SEC-092).
func (c Contact) String() string { return "contact " + c.Kind.String() }

// GoString keeps the same out of %#v.
func (c Contact) GoString() string { return c.String() }

// Scope says for whom and for which step a host works. The same step has the
// same scope when it is run again, so that keys derived from it repeat
// (CHN-014).
type Scope struct {
	Organization, App, Environment string
	Person                         string
	// Session is the engine's own name of the session, a keyed hash that
	// shows nothing of the gateway's.
	Session string
	// Step counts the steps of the session from one.
	Step uint64
}

// HostFactory makes the host of one step.
type HostFactory interface {
	Host(ctx context.Context, s Scope) (textrt.Host, error)
}

// Result is what a person learns after the session is over.
type Result struct {
	Organization, App, Environment string
	Person                         string
	Screen                         screen.Screen
}

// ResultSender brings a result to a person outside the session, such as by
// SMS.
type ResultSender interface {
	Send(ctx context.Context, r Result) error
}
