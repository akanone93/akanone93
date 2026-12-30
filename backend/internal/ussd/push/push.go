// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"errors"
	"fmt"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// The audit log's names for what this package changes.
const (
	targetApp  = "app"
	targetPush = "ussd_push"
)

// Scope names the environment of an app a push belongs to, by identifiers.
type Scope struct{ Organization, App, Environment string }

// IDs generates the identifiers of pushes.
type IDs interface{ New() (string, error) }

// Keys gives the keys of an app's pushes. They come from the text-channel key
// of the app, so that the role that queues a push and the role that sends it
// have the same ones.
type Keys interface {
	// PushKey returns the key pushes are sealed under now, and its ID.
	PushKey(ctx context.Context, organization, app string) (key []byte, id string, err error)
	// OpenPushKey returns the key with an ID, which may be an older one.
	OpenPushKey(ctx context.Context, organization, app, id string) ([]byte, error)
	// NumberHash returns the pseudonym of a number in the app, in
	// hexadecimal. It stays the same when the key is rotated (USSD-038).
	NumberHash(ctx context.Context, organization, app, number string) (string, error)
}

// Consents knows who has agreed to be called. The package that keeps the
// profiles of the text channels implements it (CHN-021).
type Consents interface {
	// MayPush reports whether a person agreed to the pushes of an app in an
	// environment. person is the Keys.NumberHash of the number. tx is bound to
	// the organisation or to the ussd role.
	MayPush(ctx context.Context, tx pgx.Tx, s Scope, person string) (bool, error)
}

// People finds the number of an end user, for a caller that knows only the
// end-user ID.
type People interface {
	// NumberOf returns the number in E.164; plxerr.ResourceNotFound when it
	// is not known.
	NumberOf(ctx context.Context, s Scope, endUser string) (string, error)
}

// Documents reads the documents a version was compiled from.
type Documents interface {
	SourceFiles(ctx context.Context, tx pgx.Tx, appID string, snapshotIDs []string) (fstest.MapFS, error)
}

// Options configures a Service.
type Options struct {
	DB    *storage.DB
	Audit *audit.Log
	IDs   IDs
	// Limits reads the limits in force for an app, in the transaction.
	Limits func(ctx context.Context, tx pgx.Tx, s Scope) (limits.Set, error)
	// Keys and Consents are what a push needs; without one of them every push
	// is refused.
	Keys     Keys
	Consents Consents
	// PINWindow reads the security setting ussdPushPinWindowSeconds of an
	// environment. Without it no push asks for a PIN.
	PINWindow func(ctx context.Context, s Scope) (time.Duration, error)
	// Approvals decides whether a use may be switched on; without it none can
	// be.
	Approvals approval.Gate

	// What follows serves the API; a process that has none of it answers no
	// prompt.

	// Documents reads the page a prompt names and what the app approved.
	Documents Documents
	// People finds a person by the end-user ID; nil allows numbers only.
	People People
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// Service keeps what an app may push and decides on pushes. It is safe for
// concurrent use.
type Service struct {
	o   Options
	now func() time.Time
}

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Audit == nil || o.IDs == nil || o.Limits == nil {
		return nil, errors.New("push: a database, an audit log, identifiers and limits are required")
	}
	now := o.Now
	if now == nil {
		now = time.Now
	}
	return &Service{o: o, now: now}, nil
}

// inOrg runs f in a transaction of an organisation.
func (s *Service) inOrg(ctx context.Context, t storage.Tenant, f func(context.Context, pgx.Tx) error) error {
	return s.o.DB.InTx(ctx, t, f) //nolint:wrapcheck // InTx wraps its own failures
}

// audit appends the entry of a change. An entry holds metadata only.
func (s *Service) audit(ctx context.Context, tx pgx.Tx, e audit.Entry) error {
	if _, err := s.o.Audit.Append(ctx, tx, e); err != nil {
		return fmt.Errorf("push: %w", err)
	}
	return nil
}

// place is an environment of an app as the database names it.
type place struct{ app, environment pgtype.UUID }

// placeOf reads the identifiers of a scope.
func placeOf(s Scope) (place, error) {
	app, err := storage.UUID(s.App)
	if err != nil {
		return place{}, fmt.Errorf("push: the app: %w", err)
	}
	environment, err := storage.UUID(s.Environment)
	if err != nil {
		return place{}, fmt.Errorf("push: the environment: %w", err)
	}
	return place{app: app, environment: environment}, nil
}

// find finds an environment of an app of the organisation by its key. An app
// in the trash, of another organisation or barred to the caller is not found.
func find(ctx context.Context, tx pgx.Tx, app, environment string) (dbgen.Environment, error) {
	missing := plxerr.New(plxerr.ResourceNotFound, "no such app or environment")
	id, err := storage.UUID(app)
	if err != nil {
		return dbgen.Environment{}, missing
	}
	q := dbgen.New(tx)
	var row dbgen.Environment
	if _, err = q.GetApp(ctx, id); err == nil {
		row, err = q.GetEnvironmentByKey(ctx, dbgen.GetEnvironmentByKeyParams{AppID: id, Key: environment})
	}
	if errors.Is(err, pgx.ErrNoRows) {
		return dbgen.Environment{}, missing
	}
	if err != nil {
		return dbgen.Environment{}, fmt.Errorf("push: find the environment: %w", err)
	}
	return row, nil
}

// The reasons a refusal carries in its detail "reason", for a caller that
// wants to tell them apart.
const (
	reasonOff        = "off"
	reasonCapability = "capability"
	reasonConsent    = "consent"
	reasonQuiet      = "quietHours"
	reasonLimit      = "dailyLimit"
	reasonPINWindow  = "pinWindow"
	reasonNoAction   = "noRecentAction"
)

// refused says why a push may not go (PLX-6308).
func refused(reason, message string) error {
	return (&plxerr.Error{Code: plxerr.PushNotAllowed, Message: message}).WithDetail("reason", reason)
}

func invalid(format string, args ...any) error {
	return plxerr.New(plxerr.InvalidFormat, format, args...)
}

func unavailable(message string) error {
	return plxerr.New(plxerr.PreconditionFailed, "%s", message)
}
