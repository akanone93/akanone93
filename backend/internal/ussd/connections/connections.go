// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package connections

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/netip"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// statusLifetime is how long the word of an instance about a connection
// counts. An instance that stops says nothing more, so its last word must not
// keep a dead connection looking ready; a running one repeats itself more
// often than this.
const statusLifetime = 2 * time.Minute

// targetAdapter is the audit log's name for a connection.
const targetAdapter = "ussd_adapter"

// IDs generates the identifiers of connections.
type IDs interface{ New() (string, error) }

// LimitsFunc returns the limits in force for an organisation, read in the
// transaction.
type LimitsFunc func(ctx context.Context, tx pgx.Tx, organizationID string) (limits.Set, error)

// Options configures a Service.
type Options struct {
	DB    *storage.DB
	Audit *audit.Log
	IDs   IDs
	// Limits reads ussd.adaptersPerOrganization.
	Limits LimitsFunc
	// Crypter wraps the data keys of the secrets (SEC-106).
	Crypter signing.Crypter
	// Approvals decides whether the connection of a code in service may be
	// replaced; nil asks for no approval.
	Approvals approval.Gate
	// ResidencyRegion is the installation's data-residency region, or "" when
	// it declares none (USSD-037).
	ResidencyRegion string
	// AllowSimulator permits connections to the simulator. Whoever reaches a
	// simulator can pose as any caller, so only a test installation sets it.
	AllowSimulator bool
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// Service configures connections. It is safe for concurrent use.
type Service struct {
	o        Options
	now      func() time.Time
	profiles []profile.Profile
}

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Audit == nil || o.IDs == nil || o.Limits == nil || o.Crypter == nil {
		return nil, errors.New("connections: a database, an audit log, identifiers, limits and a crypter are required")
	}
	if o.ResidencyRegion != "" && !regionForm.MatchString(o.ResidencyRegion) {
		return nil, errors.New("connections: the data-residency region is not an ISO 3166-1 code of two capital letters")
	}
	profiles, err := profile.Load()
	if err != nil {
		return nil, fmt.Errorf("connections: %w", err)
	}
	now := o.Now
	if now == nil {
		now = time.Now
	}
	return &Service{o: o, now: now, profiles: profiles}, nil
}

// Adapter is a configured connection without its secrets.
type Adapter struct {
	ID             string
	OrganizationID string
	Name           string
	Profile        string
	// Values are the plain fields that were filled in, by name.
	Values map[string]string
	// SecretsSet names the secret fields that have a value.
	SecretsSet []string
	Networks   []netip.Prefix
	Region     string
	Enabled    bool
	// ShortCodeIDs are the codes the connection serves.
	ShortCodeIDs []string
	// Ready says whether an instance has a working connection, and Problem is
	// the code of the last failure when none has.
	Ready   bool
	Problem string
	// OutsideResidencyRegion warns that the endpoint is not declared to stand
	// in the installation's data-residency region (USSD-037).
	OutsideResidencyRegion bool
	Version                int64
	CreatedAt              time.Time
	UpdatedAt              time.Time
}

// Profiles returns the operator profiles of the installation. A field the
// server fills in itself is left out. It needs ussd.view.
func (s *Service) Profiles(p auth.Principal) ([]profile.Profile, error) {
	if err := p.Authorize(auth.USSDView); err != nil {
		return nil, fmt.Errorf("connections: %w", err)
	}
	out := make([]profile.Profile, len(s.profiles))
	for i, from := range s.profiles {
		out[i] = from
		out[i].Fields = nil
		for _, f := range from.Fields {
			if f.Name != fieldPathSecret {
				out[i].Fields = append(out[i].Fields, f)
			}
		}
	}
	return out, nil
}

// List returns a page of the organisation's connections in the order they
// were created. It needs ussd.view.
func (s *Service) List(ctx context.Context, p auth.Principal, after storage.Cursor, size int32) ([]Adapter, error) {
	if err := p.Authorize(auth.USSDView); err != nil {
		return nil, fmt.Errorf("connections: %w", err)
	}
	var out []Adapter
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := dbgen.New(tx).ListUssdAdapters(ctx, dbgen.ListUssdAdaptersParams{
			AfterID: after.AfterID(), PageSize: size, Since: storage.Timestamp(s.now().Add(-statusLifetime)),
		})
		if err != nil {
			return fmt.Errorf("connections: list the connections: %w", err)
		}
		for _, r := range rows {
			a, err := s.adapter(r)
			if err != nil {
				return err
			}
			out = append(out, a)
		}
		return nil
	})
	return out, err
}

// read returns one connection as List does.
func (s *Service) read(ctx context.Context, tx pgx.Tx, id string) (Adapter, error) {
	uid := storage.MustUUID(id)
	rows, err := dbgen.New(tx).ListUssdAdapters(ctx, dbgen.ListUssdAdaptersParams{
		AfterID: storage.Cursor{}.AfterID(), OnlyID: uid, PageSize: 1, Since: storage.Timestamp(s.now().Add(-statusLifetime)),
	})
	if err != nil {
		return Adapter{}, fmt.Errorf("connections: read the connection: %w", err)
	}
	if len(rows) == 0 {
		return Adapter{}, noAdapter()
	}
	return s.adapter(rows[0])
}

// adapter converts a row.
func (s *Service) adapter(r dbgen.ListUssdAdaptersRow) (Adapter, error) {
	a := r.UssdAdapter
	values, err := valuesOf(a)
	if err != nil {
		return Adapter{}, err
	}
	out := Adapter{
		ID: storage.ID(a.ID), OrganizationID: storage.ID(a.OrganizationID), Name: a.Name, Profile: a.Profile,
		Values: values, SecretsSet: r.SecretsSet, Networks: a.AllowedNetworks, Region: a.Region, Enabled: a.Enabled,
		Ready: r.Ready, OutsideResidencyRegion: s.outside(a.Region),
		Version: a.Version, CreatedAt: storage.Time(a.CreatedAt), UpdatedAt: storage.Time(a.UpdatedAt),
	}
	if !r.Ready {
		out.Problem = r.Problem
	}
	for _, id := range r.ShortCodeIds {
		out.ShortCodeIDs = append(out.ShortCodeIDs, storage.ID(id))
	}
	return out, nil
}

// outside reports whether a region is not the installation's. A region
// nobody declared is outside too: it is not known to be inside.
func (s *Service) outside(region string) bool {
	return s.o.ResidencyRegion != "" && region != s.o.ResidencyRegion
}

// valuesOf reads the plain fields of a row.
func valuesOf(a dbgen.UssdAdapter) (map[string]string, error) {
	values := map[string]string{}
	if err := json.Unmarshal(a.Values, &values); err != nil {
		return nil, fmt.Errorf("connections: read the fields of connection %s: %w", storage.ID(a.ID), err)
	}
	return values, nil
}

// inOrg runs f in a transaction of the principal's organisation.
func (s *Service) inOrg(ctx context.Context, p auth.Principal, f func(context.Context, pgx.Tx) error) error {
	return s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, f) //nolint:wrapcheck // InTx wraps its own failures
}

// audit appends the entry of a change.
func (s *Service) audit(ctx context.Context, tx pgx.Tx, p auth.Principal, action audit.Action, kind, id, detail string) error {
	_, err := s.o.Audit.Append(ctx, tx, audit.Entry{
		OrganizationID: p.OrganizationID, Actor: p.Actor(), Action: action, TargetKind: kind, TargetID: id, Detail: detail,
	})
	if err != nil {
		return fmt.Errorf("connections: %w", err)
	}
	return nil
}

// readFailure tells a missing row from a failing database.
func readFailure(err error, missing error) error {
	if errors.Is(err, pgx.ErrNoRows) {
		return missing
	}
	return fmt.Errorf("connections: read a row: %w", err)
}

// violates reports whether the database refused a statement for a
// constraint, by its SQLSTATE.
func violates(err error, state string) bool {
	var pg *pgconn.PgError
	return errors.As(err, &pg) && pg.Code == state
}

// The SQLSTATEs told apart.
const (
	uniqueViolation     = "23505"
	foreignKeyViolation = "23503"
)

// noAdapter refuses a connection the organisation does not have.
func noAdapter() error { return plxerr.New(plxerr.ResourceNotFound, "no such USSD connection") }

// invalidID refuses an identifier that is not one.
func invalidID(what string) error {
	return plxerr.New(plxerr.InvalidFormat, "the %s identifier is not valid", what)
}
