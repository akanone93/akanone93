// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema"
)

// Session is the text session a confirmation is asked from.
type Session struct {
	Scope

	// Number is the person's own number in E.164, as the operator names it.
	Number string
	// ActedAt is when the person last answered a screen of the session.
	ActedAt time.Time
	// Capabilities returns the messaging capabilities a plugin of the
	// session's release declares and the app approves.
	Capabilities func(plugin string) []schema.MessagingCapability
}

// Confirmation asks the person of a session to confirm what they started.
type Confirmation struct {
	Plugin, Page string
	Params       map[string]string
	// PIN says that the confirmation asks for the PIN.
	PIN            bool
	IdempotencyKey string
}

// SessionPushes is the part of a session's host that pushes. It can reach
// nobody but the person of the session.
type SessionPushes struct {
	service *Service
	session Session
}

// ForSession returns the pushes of a session.
func ForSession(s *Service, x Session) *SessionPushes {
	return &SessionPushes{service: s, session: x}
}

// Confirm queues a confirmation and returns the push's identifier.
func (c *SessionPushes) Confirm(ctx context.Context, in Confirmation) (string, error) {
	x := c.session
	out := Request{
		Scope: x.Scope, Use: UseConfirmation, To: x.Number, Plugin: in.Plugin, Page: in.Page, Params: in.Params,
		PIN: in.PIN, ActedAt: x.ActedAt, IdempotencyKey: in.IdempotencyKey,
	}
	if x.Capabilities != nil {
		out.Capabilities = x.Capabilities(in.Plugin)
	}
	return c.service.Send(ctx, nil, out)
}
