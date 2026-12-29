// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"context"
	"encoding/hex"
	"errors"
	"fmt"
	"slices"
	"strconv"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/idempotency"
)

// The channels a message is asked for from.
const (
	ChannelApp  = "app"
	ChannelUSSD = "ussd"
)

// anyRecipientOff is the value of smsAnyRecipient that forbids every
// recipient but the person.
const anyRecipientOff = "off"

// Message is a message to send.
type Message struct {
	Scope

	// Plugin and Template name what was declared. Template is empty for a
	// link or a text the app itself hands over to the person (CHN-008).
	Plugin, Template string
	// Channel is where it was asked for: ChannelApp or ChannelUSSD.
	Channel string
	// To is the recipient in E.164, and Own says that it is the verified
	// number of the person who asked.
	To  string
	Own bool
	// Text is the message as the server wrote it.
	Text string
	// Sender replaces the sender of the settings; usually empty.
	Sender string
	// IdempotencyKey makes a repeated request one message to a number.
	IdempotencyKey string
	// Sensitive says that the text holds a sensitive value. An SMS stays with
	// operators and on phones, so such a message is refused.
	Sensitive bool
	// Capabilities are the messaging capabilities the plugin declares and the
	// app approves.
	Capabilities []schema.MessagingCapability
	// Actor is who asked, for the audit log; the server itself when empty.
	Actor audit.Actor
}

// Send checks a message and queues it, and returns its identifier. It runs in
// tx, which is bound to the organisation, or in a transaction of its own when
// tx is nil. A repeated idempotency key returns the first message.
//
// A message that may not go is PLX-6313; one above a limit is
// plxerr.LimitExceeded or, for the rate of the app, plxerr.RateLimited.
func (s *Service) Send(ctx context.Context, tx pgx.Tx, m Message) (string, error) {
	if s.o.Keys == nil {
		return "", unavailable("this server has no keys for messages")
	}
	number, err := s.permitted(ctx, m)
	if err != nil {
		return "", err
	}
	m.To = number
	pseudonym, err := s.o.Keys.NumberHash(ctx, m.Organization, m.App, number)
	if err != nil {
		return "", fmt.Errorf("messaging: the pseudonym of the recipient: %w", err)
	}
	hash, err := hex.DecodeString(pseudonym)
	if err != nil {
		return "", errors.New("messaging: the pseudonym of the recipient is not hexadecimal")
	}
	// The key comes before the transaction, because reading it may take a
	// connection of its own.
	key, keyID, err := s.o.Keys.MessageKey(ctx, m.Organization, m.App)
	if err != nil {
		return "", fmt.Errorf("messaging: the message key: %w", err)
	}
	defer clear(key)
	out := outgoing{Message: m, hash: hash, key: key, keyID: keyID}
	if tx != nil {
		return s.queue(ctx, tx, out)
	}
	var id string
	err = s.inOrg(ctx, storage.Tenant{OrganizationID: m.Organization}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		id, err = s.queue(ctx, tx, out)
		return err
	})
	if err != nil {
		return "", err
	}
	return id, nil
}

// outgoing is a permitted message with what it is stored under.
type outgoing struct {
	Message

	// hash is the pseudonym of the recipient.
	hash  []byte
	key   []byte
	keyID string
}

// permitted checks what a message is allowed by and returns its recipient in
// canonical form. No refusal shows the number.
func (s *Service) permitted(ctx context.Context, m Message) (string, error) {
	switch {
	case m.IdempotencyKey == "" || len(m.IdempotencyKey) > idempotency.MaxKeyLength:
		return "", invalid("a message needs an idempotency key of 1 to %d characters", idempotency.MaxKeyLength)
	case m.Text == "":
		return "", plxerr.New(plxerr.SMSTemplateInvalid, "the message has no text") //nolint:wrapcheck // a new Plux error
	case m.Sensitive:
		return "", refused("a sensitive value is not sent by SMS")
	case m.Sender != "" && !senderForm.MatchString(m.Sender):
		return "", errSender()
	}
	number, ok := phone.E164(m.To, "")
	if !ok {
		return "", invalid("the recipient is not a phone number in the form of E.164")
	}
	if m.Template == "" {
		if !m.Own {
			return "", refused("only a declared template goes to another recipient than the person")
		}
		return number, nil
	}
	if !slices.Contains(m.Capabilities, schema.MessagingCapabilitySms) {
		return "", refused("the plugin has no approved capability %s", schema.MessagingCapabilitySms)
	}
	if m.Own {
		return number, nil
	}
	return number, s.anyRecipient(ctx, m)
}

// anyRecipient checks what a message to another recipient than the person
// needs on top.
func (s *Service) anyRecipient(ctx context.Context, m Message) error {
	if !slices.Contains(m.Capabilities, schema.MessagingCapabilitySmsAnyRecipient) {
		return refused("the plugin has no approved capability %s", schema.MessagingCapabilitySmsAnyRecipient)
	}
	setting := anyRecipientOff
	if s.o.AnyRecipient != nil {
		var err error
		if setting, err = s.o.AnyRecipient(ctx, m.Scope); err != nil {
			return fmt.Errorf("messaging: read the security setting: %w", err)
		}
	}
	if setting == anyRecipientOff || setting == "" {
		return refused("the security settings of the environment allow messages to the person's own number only")
	}
	return nil
}

// queue stores a permitted message, unless it is there already.
func (s *Service) queue(ctx context.Context, tx pgx.Tx, m outgoing) (string, error) {
	app, err := storage.UUID(m.App)
	if err != nil {
		return "", fmt.Errorf("messaging: the app: %w", err)
	}
	env, err := storage.UUID(m.Environment)
	if err != nil {
		return "", fmt.Errorf("messaging: the environment: %w", err)
	}
	q := dbgen.New(tx)
	// Messages to one number wait for each other here, so that two at once
	// neither pass the daily limit together nor store a repeat twice.
	if err := q.LockSmsNumber(ctx, dbgen.LockSmsNumberParams{AppID: app, NumberHash: m.hash}); err != nil {
		return "", fmt.Errorf("messaging: lock the recipient: %w", err)
	}
	known, err := q.FindSmsMessage(ctx, dbgen.FindSmsMessageParams{AppID: app, NumberHash: m.hash, IdempotencyKey: m.IdempotencyKey})
	if err == nil {
		return storage.ID(known), nil
	}
	if !errors.Is(err, pgx.ErrNoRows) {
		return "", fmt.Errorf("messaging: find a repeated message: %w", err)
	}
	settings, err := q.GetSmsSettings(ctx, dbgen.GetSmsSettingsParams{AppID: app, EnvironmentID: env})
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return "", fmt.Errorf("messaging: read the settings: %w", err)
	}
	if !settings.AdapterID.Valid {
		return "", unavailable("the app has no connection for SMS in this environment")
	}
	if m.Template != "" && slices.Contains(settings.DisabledTemplates, templateName(m.Plugin, m.Template)) {
		return "", refused("the template is switched off")
	}
	if m.Sender == "" {
		m.Sender = settings.Sender
	}
	row := dbgen.InsertSmsMessageParams{
		OrganizationID: settings.OrganizationID, AppID: app, EnvironmentID: env,
		Plugin: m.Plugin, Template: m.Template, Channel: m.Channel, AdapterID: settings.AdapterID,
		NumberHash: m.hash, IdempotencyKey: m.IdempotencyKey,
	}
	return s.store(ctx, tx, m, row)
}

// store holds a message to the limits and writes it to the outbox and to the
// audit log.
func (s *Service) store(ctx context.Context, tx pgx.Tx, m outgoing, row dbgen.InsertSmsMessageParams) (string, error) {
	now := s.now()
	count, _ := segments(m.Text)
	if err := s.withinLimits(ctx, tx, m.Scope, dbgen.CountSmsToNumberParams{
		AppID: row.AppID, NumberHash: row.NumberHash, Since: storage.Timestamp(now.Add(-24 * time.Hour)),
	}, count); err != nil {
		return "", err
	}
	id, err := s.o.IDs.New()
	if err != nil {
		return "", fmt.Errorf("messaging: %w", err)
	}
	if row.KeyID, err = storage.UUID(m.keyID); err != nil {
		return "", fmt.Errorf("messaging: the message key: %w", err)
	}
	if row.Sealed, err = seal(m.key, m.Scope, id, body{To: m.To, Text: m.Text, Sender: m.Sender}); err != nil {
		return "", err
	}
	row.ID, row.At, row.ExpiresAt = storage.MustUUID(id), storage.Timestamp(now), storage.Timestamp(now.Add(expiry))
	row.Segments = int32(count) //nolint:gosec // at most sms.segmentsPerMessage
	if err := dbgen.New(tx).InsertSmsMessage(ctx, row); err != nil {
		return "", fmt.Errorf("messaging: queue the message: %w", err)
	}
	return id, s.audit(ctx, tx, queued(id, m.Message, count))
}

// withinLimits holds a message to the limits of the app.
func (s *Service) withinLimits(ctx context.Context, tx pgx.Tx, scope Scope, day dbgen.CountSmsToNumberParams, count int) error {
	set, err := s.o.Limits(ctx, tx, scope)
	if err != nil {
		return fmt.Errorf("messaging: read the limits: %w", err)
	}
	if most := set.Get(limits.SmsSegmentsPerMessage); int64(count) > most {
		return plxerr.New(plxerr.LimitExceeded, "the message takes %d segments; %s allows %d", count, limits.SmsSegmentsPerMessage, most) //nolint:wrapcheck // a new Plux error
	}
	sent, err := dbgen.New(tx).CountSmsToNumber(ctx, day)
	if err != nil {
		return fmt.Errorf("messaging: count the messages to the recipient: %w", err)
	}
	if most := set.Get(limits.SmsPerNumberPerDay); sent >= most {
		return plxerr.New(plxerr.LimitExceeded, "the recipient had the %d messages a day that %s allows", most, limits.SmsPerNumberPerDay) //nolint:wrapcheck // a new Plux error
	}
	// A message costs money, so one that cannot be counted is not sent.
	minute := strconv.FormatInt(s.now().Unix()/60, 10)
	n, err := s.o.Counter.Increment(ctx, "sms/"+scope.App+"/"+minute, 2*time.Minute)
	if err != nil {
		return fmt.Errorf("messaging: count the messages of the app: %w", err)
	}
	if most := set.Get(limits.SmsPerAppPerMinute); n > most {
		return plxerr.New(plxerr.RateLimited, "the app sends more than the %d messages a minute that %s allows", most, limits.SmsPerAppPerMinute) //nolint:wrapcheck // a new Plux error
	}
	return nil
}

// queued is the audit entry of a message: what was sent and from where, with
// neither the text nor the number.
func queued(id string, m Message, count int) audit.Entry {
	what, to := "template "+templateName(m.Plugin, m.Template), "the person"
	if m.Template == "" {
		what = "a link or text of the app"
	}
	if !m.Own {
		to = "another recipient"
	}
	if m.Actor == (audit.Actor{}) {
		m.Actor = auth.System(m.Organization).Actor()
	}
	return audit.Entry{
		OrganizationID: m.Organization, Actor: m.Actor, Action: audit.SMSQueued, TargetKind: targetMessage, TargetID: id,
		Detail: fmt.Sprintf("app %s: %s to %s, channel %s, %d segments", m.App, what, to, m.Channel, count),
	}
}

// templateName names a template in the settings.
func templateName(plugin, template string) string { return plugin + "/" + template }
