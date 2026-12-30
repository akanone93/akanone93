// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"context"
	"crypto/ecdh"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// IDs generates the identifiers of runtimes and channel keys.
type IDs interface{ New() (string, error) }

// Settings reads an environment's security settings in a transaction of its
// organisation; seccfg.Service is one.
type Settings interface {
	ValuesIn(ctx context.Context, q *dbgen.Queries, environmentID pgtype.UUID) (seccfg.Values, error)
}

// Options configures a Service.
type Options struct {
	DB    *storage.DB
	Audit *audit.Log
	IDs   IDs
	// Limits are the installation's; ussd.runtimesPerInstallation is read.
	Limits limits.Set
	// Crypter seals the text-channel keys.
	Crypter  signing.Crypter
	Settings Settings
	// Replay remembers the proofs that were used. Without it Authenticate
	// refuses to work, as in a process that has no api role.
	Replay *dpop.Replay
	// Log hears why a call was refused; nil discards it.
	Log *slog.Logger
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// Service is the registry of server runtimes. It is safe for concurrent use.
type Service struct {
	o   Options
	now func() time.Time
	log *slog.Logger

	mu    sync.Mutex
	known map[pgtype.UUID]known
}

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Audit == nil || o.IDs == nil || o.Crypter == nil || o.Settings == nil {
		return nil, errors.New("runtimes: a database, an audit log, identifiers, a crypter and settings are required")
	}
	s := &Service{o: o, now: o.Now, log: o.Log, known: map[pgtype.UUID]known{}}
	if s.now == nil {
		s.now = time.Now
	}
	if s.log == nil {
		s.log = slog.New(slog.DiscardHandler)
	}
	return s, nil
}

// Scope is what a runtime may serve: an app, or with no AppID every app of the
// organisation, those created later included.
type Scope struct {
	OrganizationID string
	AppID          string
}

// covers reports whether a scope includes another.
func (c Scope) covers(o Scope) bool {
	return c.OrganizationID == o.OrganizationID && (c.AppID == "" || c.AppID == o.AppID)
}

// Runtime is the authenticated caller of one call.
type Runtime struct {
	ID     string
	Name   string
	Scopes []Scope
	// Backend and Agreement are those of the key generation the call was
	// signed with: where the keys are, and the key to wrap content keys for.
	Backend   string
	Agreement *ecdh.PublicKey
	// ProofKey is the thumbprint of the key the call was signed with (RFC
	// 7638), which the token of a person must be bound to (USSD-022).
	ProofKey string
	// Session is the text-channel session the runtime says the call is for,
	// or "".
	Session string
}

// Serves reports whether the runtime may serve an app of an organisation. The
// caller has read the two together: with a scope of every app, it does not
// tell whether the app is the organisation's (see Service.Organization).
func (r Runtime) Serves(organizationID, appID string) bool {
	return organizationID != "" && appID != "" && slices.ContainsFunc(r.Scopes, func(c Scope) bool {
		return c.covers(Scope{OrganizationID: organizationID, AppID: appID})
	})
}

// installation is the tenant that sees the runtimes.
var installation = storage.Tenant{Scope: storage.ScopeInstallation}

// inInstallation runs f in a transaction that sees the runtimes.
func (s *Service) inInstallation(ctx context.Context, f func(context.Context, pgx.Tx) error) error {
	return s.o.DB.InTx(ctx, installation, f) //nolint:wrapcheck // InTx wraps its own failures
}

// administrator refuses everyone but an installation administrator who holds
// ussd.runtimes.manage in the organisation the call acts in and has just
// confirmed their presence. A runtime gets the confidential releases of every
// app in its scope, so this asks for both (USSD-031, SEC-103).
func administrator(p auth.Principal) error {
	if err := p.Authorize(auth.USSDRuntimesManage); err != nil {
		return fmt.Errorf("runtimes: %w", err)
	}
	if p.Kind != auth.KindUser || !p.InstallationAdmin {
		return plxerr.New(plxerr.PermissionDenied, "only an installation administrator manages server runtimes")
	}
	if !p.SecondFactor {
		return plxerr.New(plxerr.MultiFactorRequired, "managing server runtimes requires a second factor in this session")
	}
	return p.StepUpError(auth.StepUpWindow) //nolint:wrapcheck // a domain error
}

// The kinds the audit log knows this package's targets and actors by.
const (
	targetRuntime    = "server_runtime"
	targetChannelKey = "text_channel_key"
	actorRuntime     = "server_runtime"
)

// audit appends an entry. The detail never holds a key, a fingerprint or a
// text a person wrote.
func (s *Service) audit(ctx context.Context, tx pgx.Tx, e audit.Entry) error {
	if _, err := s.o.Audit.Append(ctx, tx, e); err != nil {
		return fmt.Errorf("runtimes: %w", err)
	}
	return nil
}

// auditRuntime appends an entry about a runtime to the installation's chain.
func (s *Service) auditRuntime(ctx context.Context, tx pgx.Tx, p auth.Principal, action audit.Action, id, detail string) error {
	return s.audit(ctx, tx, audit.Entry{Actor: p.Actor(), Action: action, TargetKind: targetRuntime, TargetID: id, Detail: detail})
}

// maxAuditedScopes bounds the scopes an audit entry spells out.
const maxAuditedScopes = 20

// describe writes scopes for the audit log.
func describe(scopes []Scope) string {
	var out []string
	for _, c := range scopes[:min(len(scopes), maxAuditedScopes)] {
		if c.AppID == "" {
			out = append(out, "every app of organisation "+c.OrganizationID)
			continue
		}
		out = append(out, "app "+c.AppID)
	}
	if more := len(scopes) - maxAuditedScopes; more > 0 {
		out = append(out, fmt.Sprintf("%d more", more))
	}
	return strings.Join(out, ", ")
}
