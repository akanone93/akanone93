// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"errors"
	"fmt"
	"io/fs"
	"regexp"
	"strings"
	"testing/fstest"
	"time"
	"unicode"
	"unicode/utf8"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// Bounds on what a person writes; they keep a list readable and are not
// capacity limits. A field can hold a chain of PEM certificates.
const (
	maxName   = 64
	maxText   = 16 << 10
	maxReason = 500
)

// regionForm is an ISO 3166-1 alpha-2 code.
var regionForm = regexp.MustCompile(`^[A-Z]{2}$`)

// IDs generates the identifiers of the rows.
type IDs interface{ New() (string, error) }

// Drafts reads an app's project as it is drafted now, in the caller's
// transaction. document.Service is one.
type Drafts interface {
	DraftFiles(ctx context.Context, tx pgx.Tx, appID string) (fstest.MapFS, error)
}

// LimitsFunc returns the limits in force for an app, read in the
// transaction.
type LimitsFunc func(ctx context.Context, tx pgx.Tx, organizationID, appID string) (limits.Set, error)

// Options configures a Service.
type Options struct {
	DB    *storage.DB
	Audit *audit.Log
	IDs   IDs
	// Limits reads ussd.exceptionsPerApp, and the bounds of a test call.
	Limits LimitsFunc
	// Crypter wraps the data keys of the secrets (SEC-106).
	Crypter signing.Crypter
	// Approvals has each exception approved. It is required: without the
	// engine nobody could approve one.
	Approvals approval.Gate
	// Drafts shows which guards and functions an app has.
	Drafts Drafts
	// ResidencyRegion is the installation's data-residency region, or "" when
	// it declares none (USSD-037).
	ResidencyRegion string
	// Policy says which addresses an endpoint may have beside public ones.
	// The zero value is right for every installation; tests allow loopback.
	Policy httpx.Policy
	// Functions returns the way to a delegate that is a Plux Function, for a
	// test call. Nil refuses the test of one.
	Functions func(DelegateFunction) delegate.Transport
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// DelegateFunction names the function that is a delegate, and the app and the
// environment it runs for by their identifiers.
type DelegateFunction struct{ Organization, App, Environment, Name string }

// Service configures delegates, keys and exceptions. It is safe for
// concurrent use.
type Service struct {
	o   Options
	now func() time.Time
}

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Audit == nil || o.IDs == nil || o.Limits == nil || o.Crypter == nil || o.Approvals == nil || o.Drafts == nil {
		return nil, errors.New("registry: a database, an audit log, identifiers, limits, a crypter, an approval engine and drafts are required")
	}
	if o.ResidencyRegion != "" && !regionForm.MatchString(o.ResidencyRegion) {
		return nil, errors.New("registry: the data-residency region is not an ISO 3166-1 code of two capital letters")
	}
	now := o.Now
	if now == nil {
		now = time.Now
	}
	return &Service{o: o, now: now}, nil
}

// AppTarget is an app in one environment, as a person names it: the app's
// identifier and the environment's key.
type AppTarget struct{ App, Environment string }

// place is an app and an environment of the organisation.
type place struct {
	app pgtype.UUID
	env dbgen.Environment
}

// find finds an app of the organisation and its environment. An app in the
// trash, of another organisation or barred to the caller is not found.
func find(ctx context.Context, tx pgx.Tx, t AppTarget) (place, error) {
	missing := plxerr.New(plxerr.ResourceNotFound, "no such app or environment")
	app, err := storage.UUID(t.App)
	if err != nil {
		return place{}, missing
	}
	q := dbgen.New(tx)
	if _, err := q.GetApp(ctx, app); err != nil {
		return place{}, readFailure(err, missing)
	}
	env, err := q.GetEnvironmentByKey(ctx, dbgen.GetEnvironmentByKeyParams{AppID: app, Key: t.Environment})
	if err != nil {
		return place{}, readFailure(err, missing)
	}
	return place{app: app, env: env}, nil
}

// inOrg runs f in a transaction of the principal's organisation.
func (s *Service) inOrg(ctx context.Context, p auth.Principal, f func(context.Context, pgx.Tx) error) error {
	return s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, f) //nolint:wrapcheck // InTx wraps its own failures
}

// audit appends the entry of a change.
func (s *Service) audit(ctx context.Context, tx pgx.Tx, organizationID string, actor audit.Actor, action audit.Action, kind, id, detail string) error {
	_, err := s.o.Audit.Append(ctx, tx, audit.Entry{
		OrganizationID: organizationID, Actor: actor, Action: action, TargetKind: kind, TargetID: id, Detail: detail,
	})
	if err != nil {
		return fmt.Errorf("registry: %w", err)
	}
	return nil
}

// outside reports whether a region is not the installation's. A region
// nobody declared is outside too: it is not known to be inside.
func (s *Service) outside(region string) bool {
	return s.o.ResidencyRegion != "" && region != s.o.ResidencyRegion
}

// checkText bounds what a person writes in one line.
func checkText(what, text string, most int) error {
	if text == "" || !utf8.ValidString(text) || utf8.RuneCountInString(text) > most || strings.IndexFunc(text, unicode.IsControl) >= 0 {
		return plxerr.New(plxerr.InvalidFormat, "%s is 1 to %d characters without control characters", what, most)
	}
	return nil
}

// draft reads the app's project.
func (s *Service) draft(ctx context.Context, tx pgx.Tx, app string) (fs.FS, error) {
	files, err := s.o.Drafts.DraftFiles(ctx, tx, app)
	if err != nil {
		return nil, fmt.Errorf("registry: read the app's project: %w", err)
	}
	return files, nil
}

// readFailure tells a missing row from a failing database.
func readFailure(err error, missing error) error {
	if errors.Is(err, pgx.ErrNoRows) {
		return missing
	}
	return fmt.Errorf("registry: read a row: %w", err)
}

// uniqueViolation is the SQLSTATE of a row that exists already.
const uniqueViolation = "23505"

// exists reports whether the database refused a row that exists already.
func exists(err error) bool {
	var pg *pgconn.PgError
	return errors.As(err, &pg) && pg.Code == uniqueViolation
}

// changedSince refuses a change that was decided on another version.
func changedSince(what string, version int64) error {
	return plxerr.New(plxerr.RevisionConflict, "%s is not at version %d; read it again", what, version)
}

// invalidID refuses an identifier that is not one.
func invalidID(what string) error {
	return plxerr.New(plxerr.InvalidFormat, "the %s identifier is not valid", what)
}
