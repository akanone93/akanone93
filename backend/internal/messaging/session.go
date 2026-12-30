// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"context"

	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// Session is the text session messages are sent from.
type Session struct {
	Scope

	// Channel is the session's channel, such as ChannelUSSD.
	Channel string
	// Number is the person's own number in E.164, as the operator names it.
	Number string
	// Capabilities returns the messaging capabilities a plugin of the
	// session's release declares and the app approves.
	Capabilities func(plugin string) []schema.MessagingCapability
}

// SessionMessages is the part of a session's textrt.Host that sends SMS.
type SessionMessages struct {
	service *Service
	session Session
}

// ForSession returns the messages of a session.
func ForSession(s *Service, x Session) *SessionMessages {
	return &SessionMessages{service: s, session: x}
}

// SendSMS queues what the session sends. The text runtime has written the
// text and refuses a sensitive value. A message without a template is a link
// or a text the app hands over, and goes to the person only (CHN-008).
func (m *SessionMessages) SendSMS(ctx context.Context, t textrt.TemplateSMS) error {
	x := m.session
	out := Message{
		Scope: x.Scope, Plugin: t.Plugin, Template: t.Template, Channel: x.Channel, To: x.Number, Own: true,
		Text: t.Text, IdempotencyKey: t.IdempotencyKey,
	}
	if t.To != "" && t.To != x.Number {
		out.To, out.Own = t.To, false
	}
	if x.Capabilities != nil {
		out.Capabilities = x.Capabilities(t.Plugin)
	}
	_, err := m.service.Send(ctx, nil, out)
	return err
}
