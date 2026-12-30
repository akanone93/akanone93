// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"encoding/hex"
	"errors"
	"fmt"
	"slices"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/idempotency"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// expiry is how long a push waits for its hand-over, and how long after an
// action of the person a confirmation may be asked for. A screen that appears
// later has nothing to do any more with what caused it.
const expiry = 5 * time.Minute

// capabilityPush is the name of adapter.CapabilityPush in a profile.
const capabilityPush = "push"

// Use is what a push is for.
type Use string

// The uses. A PIN is asked within one of them, and has a switch of its own.
const (
	// UseConfirmation confirms what the person has just started. It needs an
	// action that Acted has remembered.
	UseConfirmation Use = "confirmation"
	// UseServerPrompt is started by a server of the app.
	UseServerPrompt Use = "serverPrompt"
)

// Request is a push to send.
type Request struct {
	Scope

	Use Use
	// To is the person's number in E.164.
	To string
	// Plugin and Page name the page that opens, and Params are its
	// parameters. They are all a push says: there is no field for a text.
	Plugin, Page string
	Params       map[string]string
	// PIN says that the session of the push may ask for the PIN.
	PIN bool
	// IdempotencyKey makes a repeated request one push to a number.
	IdempotencyKey string
	// Capabilities are the messaging capabilities the plugin declares and the
	// app approves.
	Capabilities []schema.MessagingCapability
	// Actor is who asked, for the audit log; the server itself when empty.
	Actor audit.Actor
}

// Send checks a push and queues it, and returns its identifier. It runs in
// tx, which is bound to the organisation, or in a transaction of its own when
// tx is nil. A repeated idempotency key returns the first push.
//
// A push that may not go is PLX-6308, with the reason in its detail "reason",
// and PLX-3203 when the operator's connection cannot push.
func (s *Service) Send(ctx context.Context, tx pgx.Tx, r Request) (string, error) {
	if s.o.Keys == nil || s.o.Consents == nil {
		return "", unavailable("this server cannot send pushes: it has no keys or no consents")
	}
	number, err := permitted(r)
	if err != nil {
		return "", err
	}
	r.To = number
	out := outgoing{Request: r}
	if out.place, err = placeOf(r.Scope); err != nil {
		return "", err
	}
	// What may take a connection of its own comes before the transaction.
	if r.PIN && s.o.PINWindow != nil {
		if out.window, err = s.o.PINWindow(ctx, r.Scope); err != nil {
			return "", fmt.Errorf("push: read the security setting: %w", err)
		}
	}
	if out.person, out.hash, err = s.pseudonym(ctx, r.Scope, number); err != nil {
		return "", err
	}
	if out.key, out.keyID, err = s.o.Keys.PushKey(ctx, r.Organization, r.App); err != nil {
		return "", fmt.Errorf("push: the push key: %w", err)
	}
	defer clear(out.key)
	if tx != nil {
		return s.queue(ctx, tx, out)
	}
	var id string
	err = s.inOrg(ctx, storage.Tenant{OrganizationID: r.Organization}, func(ctx context.Context, tx pgx.Tx) error {
		id, err = s.queue(ctx, tx, out)
		return err
	})
	if err != nil {
		return "", err
	}
	return id, nil
}

// outgoing is a request with what it is stored under.
type outgoing struct {
	Request

	place place
	// person is the pseudonym of the number in hexadecimal, and hash its
	// bytes.
	person string
	hash   []byte
	key    []byte
	keyID  string
	// window is how long after an action of the person a PIN may be asked;
	// zero is never.
	window time.Duration
}

// permitted checks what does not depend on the person and returns the number
// in canonical form. No refusal shows the number.
func permitted(r Request) (string, error) {
	switch {
	case r.IdempotencyKey == "" || len(r.IdempotencyKey) > idempotency.MaxKeyLength:
		return "", invalid("a push needs an idempotency key of 1 to %d characters", idempotency.MaxKeyLength)
	case r.Use != UseConfirmation && r.Use != UseServerPrompt:
		return "", plxerr.New(plxerr.InvalidEnumValue, "the use of a push is %q or %q", UseConfirmation, UseServerPrompt)
	case r.Plugin == "" || r.Page == "":
		return "", invalid("a push names a plugin and one of its pages")
	}
	number, ok := phone.E164(r.To, "")
	if !ok {
		return "", invalid("the recipient is not a phone number in the form of E.164")
	}
	if !slices.Contains(r.Capabilities, schema.MessagingCapabilityUssdPush) {
		return "", refused(reasonCapability, "the plugin has no approved capability "+string(schema.MessagingCapabilityUssdPush))
	}
	return number, nil
}

// pseudonym returns the keyed hash of a number, as text and as bytes.
func (s *Service) pseudonym(ctx context.Context, scope Scope, number string) (string, []byte, error) {
	text, err := s.o.Keys.NumberHash(ctx, scope.Organization, scope.App, number)
	if err != nil {
		return "", nil, fmt.Errorf("push: the pseudonym of the person: %w", err)
	}
	hash, err := hex.DecodeString(text)
	if err != nil {
		return "", nil, errors.New("push: the pseudonym of the person is not hexadecimal")
	}
	return text, hash, nil
}

// Acted remembers that a person did something in an app, such as starting a
// transfer. For a short time after that a push may confirm it or ask for the
// PIN. The caller has seen it happen: it is never a word of somebody else.
func (s *Service) Acted(ctx context.Context, scope Scope, number string) error {
	if s.o.Keys == nil {
		return unavailable("this server has no keys for pushes")
	}
	canonical, ok := phone.E164(number, "")
	if !ok {
		return invalid("the number is not in the form of E.164")
	}
	where, err := placeOf(scope)
	if err != nil {
		return err
	}
	_, hash, err := s.pseudonym(ctx, scope, canonical)
	if err != nil {
		return err
	}
	return s.inOrg(ctx, storage.Tenant{OrganizationID: scope.Organization}, func(ctx context.Context, tx pgx.Tx) error {
		if err := dbgen.New(tx).RecordUssdPushAction(ctx, dbgen.RecordUssdPushActionParams{
			AppID: where.app, EnvironmentID: where.environment, OrganizationID: storage.MustUUID(scope.Organization),
			NumberHash: hash, ActedAt: storage.Timestamp(s.now()),
		}); err != nil {
			return fmt.Errorf("push: remember an action: %w", err)
		}
		return nil
	})
}

// queue stores a push, unless it is there already.
func (s *Service) queue(ctx context.Context, tx pgx.Tx, o outgoing) (string, error) {
	q := dbgen.New(tx)
	// Pushes to one number wait for each other here, so that two at once
	// neither pass the daily limit together nor store a repeat twice.
	if err := q.LockUssdPushNumber(ctx, dbgen.LockUssdPushNumberParams{AppID: o.place.app, NumberHash: o.hash}); err != nil {
		return "", fmt.Errorf("push: lock the person: %w", err)
	}
	if known, found, err := repeated(ctx, q, o); found || err != nil {
		return known, err
	}
	now := s.now()
	if _, err := allowed(ctx, tx, s.o.Consents, now, o.Scope, o.place, o.Use, o.PIN, o.person); err != nil {
		return "", err
	}
	row := dbgen.InsertUssdPushParams{
		OrganizationID: storage.MustUUID(o.Organization), AppID: o.place.app, EnvironmentID: o.place.environment,
		PushUse: string(o.Use), Plugin: o.Plugin, Page: o.Page, NumberHash: o.hash, IdempotencyKey: o.IdempotencyKey,
		At: storage.Timestamp(now), ExpiresAt: storage.Timestamp(now.Add(expiry)),
	}
	acted, err := lastActed(ctx, q, o, now)
	if err != nil {
		return "", err
	}
	// This is not asked again when the push leaves: one that was queued in
	// time may use the whole of its own expiry.
	if o.Use == UseConfirmation && !now.Before(acted.Add(expiry)) {
		return "", refused(reasonNoAction, "a confirmation needs something the person has just done in the app")
	}
	if o.PIN {
		until, err := pinUntil(o.window, acted, now)
		if err != nil {
			return "", err
		}
		row.PinUntil = storage.Timestamp(until)
		if until.Before(now.Add(expiry)) {
			row.ExpiresAt = row.PinUntil
		}
	}
	if err := s.withinLimit(ctx, tx, o, now); err != nil {
		return "", err
	}
	code, err := codeFor(ctx, q, o.place, phone.Region(o.To))
	if err != nil {
		return "", err
	}
	row.AdapterID, row.ShortCode = code.AdapterID, code.Code
	return s.store(ctx, tx, o, row)
}

// repeated finds the push a key was used for before. A key that comes with
// another push is a mistake of the caller, who would take the first one's
// identifier for the second's.
func repeated(ctx context.Context, q *dbgen.Queries, o outgoing) (string, bool, error) {
	known, err := q.FindUssdPush(ctx, dbgen.FindUssdPushParams{
		AppID: o.place.app, EnvironmentID: o.place.environment, NumberHash: o.hash, IdempotencyKey: o.IdempotencyKey,
	})
	if errors.Is(err, pgx.ErrNoRows) {
		return "", false, nil
	}
	if err != nil {
		return "", false, fmt.Errorf("push: find a repeated push: %w", err)
	}
	if known.PushUse != string(o.Use) || known.Plugin != o.Plugin || known.Page != o.Page || known.WithPin != o.PIN {
		return "", false, plxerr.New(plxerr.IdempotencyConflict, "the idempotency key was used for another push to this person")
	}
	return storage.ID(known.ID), true, nil
}

// allowed checks what a push needs when it is asked for and again when it
// leaves, and returns the registered name its screen begins with.
func allowed(ctx context.Context, tx pgx.Tx, consents Consents, now time.Time, scope Scope, where place, use Use, pin bool, person string) (string, error) {
	q := dbgen.New(tx)
	settings, err := q.GetUssdPushSettings(ctx, dbgen.GetUssdPushSettingsParams{AppID: where.app, EnvironmentID: where.environment})
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return "", fmt.Errorf("push: read the settings: %w", err)
	}
	// Without a row every switch is off.
	switch {
	case use == UseConfirmation && !settings.Confirmation:
		return "", refused(reasonOff, "confirmations by push are switched off")
	case use == UseServerPrompt && !settings.ServerPrompt:
		return "", refused(reasonOff, "prompts of the server by push are switched off")
	case pin && !settings.PinInPush:
		return "", refused(reasonOff, "the PIN in a push is switched off")
	}
	channel, err := q.GetUssdSettings(ctx, dbgen.GetUssdSettingsParams{AppID: where.app, EnvironmentID: where.environment})
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return "", fmt.Errorf("push: read the settings of the channel: %w", err)
	}
	if channel.Paused {
		return "", unavailable("the app is paused on USSD")
	}
	agreed, err := consents.MayPush(ctx, tx, scope, person)
	if err != nil {
		return "", fmt.Errorf("push: read the consent: %w", err)
	}
	if !agreed {
		return "", refused(reasonConsent, "the person has not agreed to pushes")
	}
	hours, err := zoned(int(settings.QuietStart), int(settings.QuietEnd), settings.TimeZone)
	if err != nil {
		return "", err
	}
	if hours.contains(now) {
		return "", refused(reasonQuiet, "it is within the quiet hours of the app")
	}
	return settings.RegisteredName, nil
}

// lastActed returns when the person last did something in the app and the
// environment, as Acted has it. A zero time is never, or a push that does not
// depend on it.
func lastActed(ctx context.Context, q *dbgen.Queries, o outgoing, now time.Time) (time.Time, error) {
	if !o.PIN && o.Use != UseConfirmation {
		return time.Time{}, nil
	}
	seen, err := q.GetUssdPushAction(ctx, dbgen.GetUssdPushActionParams{AppID: o.place.app, EnvironmentID: o.place.environment, NumberHash: o.hash})
	if errors.Is(err, pgx.ErrNoRows) {
		return time.Time{}, nil
	}
	if err != nil {
		return time.Time{}, fmt.Errorf("push: read the last action: %w", err)
	}
	// The clocks of two instances differ a little; that lengthens no window.
	if acted := storage.Time(seen); acted.Before(now) {
		return acted, nil
	}
	return now, nil
}

// pinUntil returns until when the PIN may be asked: the window after the last
// thing the person did. A setting of zero, as in the profile maximum, allows
// it at no time.
func pinUntil(window time.Duration, acted, now time.Time) (time.Time, error) {
	until := acted.Add(window)
	if window <= 0 || !now.Before(until) {
		return time.Time{}, refused(reasonPINWindow, "a PIN is asked only shortly after the person did something in the app")
	}
	return until, nil
}

// withinLimit holds a push to the daily limit of the person.
func (s *Service) withinLimit(ctx context.Context, tx pgx.Tx, o outgoing, now time.Time) error {
	set, err := s.o.Limits(ctx, tx, o.Scope)
	if err != nil {
		return fmt.Errorf("push: read the limits: %w", err)
	}
	sent, err := dbgen.New(tx).CountUssdPushesToNumber(ctx, dbgen.CountUssdPushesToNumberParams{
		AppID: o.place.app, NumberHash: o.hash, Since: storage.Timestamp(now.Add(-24 * time.Hour)),
	})
	if err != nil {
		return fmt.Errorf("push: count the pushes to the person: %w", err)
	}
	if most := set.Get(limits.UssdPushPerNumberPerDay); sent >= most {
		return refused(reasonLimit, fmt.Sprintf("the person had the %d pushes a day that %s allows", most, limits.UssdPushPerNumberPerDay))
	}
	return nil
}

// codeFor chooses the short code a push comes from: one that opens the app,
// is dialled in the person's country and has a connection that can push.
func codeFor(ctx context.Context, q *dbgen.Queries, where place, country string) (dbgen.ListUssdPushCodesRow, error) {
	rows, err := q.ListUssdPushCodes(ctx, dbgen.ListUssdPushCodesParams{AppID: where.app, EnvironmentID: where.environment})
	if err != nil {
		return dbgen.ListUssdPushCodesRow{}, fmt.Errorf("push: list the short codes of the app: %w", err)
	}
	rows = slices.DeleteFunc(rows, func(r dbgen.ListUssdPushCodesRow) bool { return r.Country != country })
	for _, r := range rows {
		p, err := profile.Lookup(r.Profile)
		if err != nil {
			return dbgen.ListUssdPushCodesRow{}, fmt.Errorf("push: the profile of the connection: %w", err)
		}
		if slices.Contains(p.Capabilities, capabilityPush) {
			return r, nil
		}
	}
	if len(rows) == 0 {
		return dbgen.ListUssdPushCodesRow{}, plxerr.New(plxerr.ShortCodeProviderMissing, "no active short code of the person's country opens the app through an enabled connection")
	}
	return dbgen.ListUssdPushCodesRow{}, adapter.Missing(capabilityPush) //nolint:wrapcheck // a Plux error
}

// store writes a push to the outbox and to the audit log.
func (s *Service) store(ctx context.Context, tx pgx.Tx, o outgoing, row dbgen.InsertUssdPushParams) (string, error) {
	id, err := s.o.IDs.New()
	if err != nil {
		return "", fmt.Errorf("push: %w", err)
	}
	if row.KeyID, err = storage.UUID(o.keyID); err != nil {
		return "", fmt.Errorf("push: the push key: %w", err)
	}
	if row.Sealed, err = seal(o.key, o.Scope, id, body{To: o.To, Params: o.Params}); err != nil {
		return "", err
	}
	row.ID = storage.MustUUID(id)
	if err := dbgen.New(tx).InsertUssdPush(ctx, row); err != nil {
		return "", fmt.Errorf("push: queue the push: %w", err)
	}
	return id, s.audit(ctx, tx, queued(id, o.Request, row.AdapterID))
}

// queued is the audit entry of a push: what opens and why, with neither the
// number nor a parameter.
func queued(id string, r Request, connection pgtype.UUID) audit.Entry {
	pin := "without a PIN"
	if r.PIN {
		pin = "with a PIN"
	}
	if r.Actor == (audit.Actor{}) {
		r.Actor = auth.System(r.Organization).Actor()
	}
	return audit.Entry{
		OrganizationID: r.Organization, Actor: r.Actor, Action: audit.USSDPushQueued, TargetKind: targetPush, TargetID: id,
		Detail: fmt.Sprintf("app %s: %s of %s/%s %s, connection %s", r.App, r.Use, r.Plugin, r.Page, pin, storage.ID(connection)),
	}
}
