// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"context"
	"errors"
	"fmt"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// IDs generates the identifiers of codes and routes.
type IDs interface{ New() (string, error) }

// LimitsFunc returns the limits in force for an organisation, read in the
// transaction.
type LimitsFunc func(ctx context.Context, tx pgx.Tx, organizationID string) (limits.Set, error)

// Drafts reads the current draft of an app and its plugins in the Git
// layout; document.Service is one.
type Drafts interface {
	DraftFiles(ctx context.Context, tx pgx.Tx, appID string) (fstest.MapFS, error)
}

// Options configures a Service.
type Options struct {
	DB    *storage.DB
	Audit *audit.Log
	IDs   IDs
	// Limits reads ussd.shortCodesPerOrganization, ussd.homeMenuItems,
	// ussd.subCodeDepth and ussd.screenCharsGsm.
	Limits LimitsFunc
	// Drafts shows whether a sub-code leads to something the app offers on
	// the channel.
	Drafts Drafts
	// Changed is told, in the transaction of the change, of each
	// environment whose routes or codes changed, so that what is signed
	// from them follows (USSD-036); nil where nothing is.
	Changed func(ctx context.Context, tx pgx.Tx, organizationID, environmentID string) error
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// Service is the control plane of short codes, their routes and the
// channel's settings. It is safe for concurrent use.
type Service struct {
	o   Options
	now func() time.Time
}

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Audit == nil || o.IDs == nil || o.Limits == nil || o.Drafts == nil {
		return nil, errors.New("routing: a database, an audit log, identifiers, limits and drafts are required")
	}
	now := o.Now
	if now == nil {
		now = time.Now
	}
	return &Service{o: o, now: now}, nil
}

// audit appends the entry of a change. The detail never holds a one-time
// number, and no free text a person wrote, which could hold a phone number.
func (s *Service) audit(ctx context.Context, tx pgx.Tx, organizationID string, actor audit.Actor, action audit.Action, kind, id, detail string) error {
	_, err := s.o.Audit.Append(ctx, tx, audit.Entry{
		OrganizationID: organizationID, Actor: actor, Action: action, TargetKind: kind, TargetID: id, Detail: detail,
	})
	if err != nil {
		return fmt.Errorf("routing: %w", err)
	}
	return nil
}

// environments returns the environments a code routes to.
func environments(ctx context.Context, tx pgx.Tx, code pgtype.UUID) ([]pgtype.UUID, error) {
	ids, err := dbgen.New(tx).ListShortCodeEnvironments(ctx, code)
	if err != nil {
		return nil, fmt.Errorf("routing: list the environments: %w", err)
	}
	return ids, nil
}

// changed tells of every environment of ids once.
func (s *Service) changed(ctx context.Context, tx pgx.Tx, organizationID string, ids ...pgtype.UUID) error {
	if s.o.Changed == nil {
		return nil
	}
	seen := map[pgtype.UUID]bool{}
	for _, id := range ids {
		if seen[id] {
			continue
		}
		seen[id] = true
		if err := s.o.Changed(ctx, tx, organizationID, storage.ID(id)); err != nil {
			return fmt.Errorf("routing: %w", err)
		}
	}
	return nil
}

// limits reads the organisation's limits.
func (s *Service) limits(ctx context.Context, tx pgx.Tx, organizationID string) (limits.Set, error) {
	set, err := s.o.Limits(ctx, tx, organizationID)
	if err != nil {
		return limits.Set{}, fmt.Errorf("routing: read the limits: %w", err)
	}
	return set, nil
}

// inOrg runs f in a transaction of the principal's organisation.
func (s *Service) inOrg(ctx context.Context, p auth.Principal, f func(context.Context, pgx.Tx) error) error {
	return s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, f) //nolint:wrapcheck // InTx wraps its own failures
}

// administrator refuses everyone but an installation administrator who has
// just confirmed their presence: approving a code gives an organisation the
// traffic of everybody who dials it, so it asks for as much as
// ussd.shortcodes.manage does in an organisation (USSD-012, SEC-103).
func administrator(id auth.Identity) error {
	if id.Kind != auth.KindUser || !id.InstallationAdmin {
		return plxerr.New(plxerr.PermissionDenied, "only an installation administrator confirms and decides on short codes")
	}
	if !id.SecondFactor {
		return plxerr.New(plxerr.MultiFactorRequired, "deciding on a short code requires a second factor in this session")
	}
	return id.StepUpError(auth.StepUpWindow) //nolint:wrapcheck // a domain error
}
