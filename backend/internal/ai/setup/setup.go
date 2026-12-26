// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package setup

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// IDs generates identifiers.
type IDs interface{ New() (string, error) }

// LimitsFunc returns the limits in force for an organisation, or, for an
// empty one, for the installation.
type LimitsFunc func(ctx context.Context, tx pgx.Tx, organizationID string) (limits.Set, error)

// Options configures a Service.
type Options struct {
	DB      *storage.DB
	Audit   *audit.Log
	IDs     IDs
	Limits  LimitsFunc
	Crypter signing.Crypter
	// Enabled permits AI in this installation (ai.enabled).
	Enabled bool
	// Local reports whether a base URL is a model server inside the
	// installation (egress.ai.privateHosts).
	Local func(baseURL string) bool
	// QueueTest queues the test of a model in the caller's transaction.
	QueueTest func(ctx context.Context, tx pgx.Tx, organizationID, modelID string) error
	// Transport is the way to a provider's host, through the egress proxy.
	// Only the ai role has one; without it Connect fails.
	Transport func(host string) http.RoundTripper
}

// Service manages providers, models, choices and policies.
type Service struct{ o Options }

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Audit == nil || o.IDs == nil || o.Limits == nil || o.Crypter == nil || o.Local == nil || o.QueueTest == nil {
		return nil, errors.New("setup: a database, an audit log, identifiers, limits, a crypter, the local hosts and a queue are required")
	}
	return &Service{o: o}, nil
}

// Scope is the authority under which something is set up: an
// organisation's, or the installation's.
type Scope struct {
	organizationID string
	actor          audit.Actor
}

// Organization is the scope of the organisation a principal acts in. It
// needs ai.manage.
func Organization(p auth.Principal) (Scope, error) {
	if err := p.Authorize(auth.AIManage); err != nil {
		return Scope{}, err //nolint:wrapcheck // a domain error
	}
	return Scope{organizationID: p.OrganizationID, actor: p.Actor()}, nil
}

// Installation is the scope of the whole installation. It needs an
// installation administrator, with a second factor and a fresh step-up as
// ai.manage needs them in an organisation (SEC-103): what is set here
// reaches every organisation.
func Installation(id auth.Identity) (Scope, error) {
	if id.Kind != auth.KindUser || !id.InstallationAdmin {
		return Scope{}, plxerr.New(plxerr.PermissionDenied, "only an installation administrator manages the installation's AI providers")
	}
	if !id.SecondFactor {
		return Scope{}, plxerr.New(plxerr.MultiFactorRequired, "%s requires a second factor in this session", auth.AIManage)
	}
	if err := id.StepUpError(auth.StepUpWindow); err != nil {
		return Scope{}, err //nolint:wrapcheck // a domain error
	}
	return Scope{actor: id.Actor()}, nil
}

// Key names the scope, for page tokens and logs.
func (sc Scope) Key() string {
	if sc.organizationID == "" {
		return "installation"
	}
	return sc.organizationID
}

// inScope runs f in a transaction that sees what the scope may see.
func (s *Service) inScope(ctx context.Context, sc Scope, f func(context.Context, pgx.Tx, *dbgen.Queries) error) error {
	return s.inTx(ctx, sc.organizationID, f)
}

// inTx runs f in a transaction of an organisation, or of the installation.
func (s *Service) inTx(ctx context.Context, organizationID string, f func(context.Context, pgx.Tx, *dbgen.Queries) error) error {
	t := storage.Tenant{OrganizationID: organizationID}
	if organizationID == "" {
		t.Scope = storage.ScopeInstallation
	}
	return s.o.DB.InTx(ctx, t, func(ctx context.Context, tx pgx.Tx) error { return f(ctx, tx, dbgen.New(tx)) }) //nolint:wrapcheck // InTx wraps its own failures
}

// org is the scope's organisation as stored: NULL for the installation.
func (sc Scope) org() pgtype.UUID {
	id, _ := storage.NullUUID(sc.organizationID)
	return id
}

// record appends an audit entry to the scope's chain.
func (s *Service) record(ctx context.Context, tx pgx.Tx, sc Scope, action audit.Action, kind, id, detail string) error {
	_, err := s.o.Audit.Append(ctx, tx, audit.Entry{
		OrganizationID: sc.organizationID, Actor: sc.actor, Action: action, TargetKind: kind, TargetID: id, Detail: detail,
	})
	if err != nil {
		return fmt.Errorf("setup: %w", err)
	}
	return nil
}

// permitted refuses setting anything up while the installation does not
// permit AI: it could not be tested, let alone used.
func (s *Service) permitted() error {
	if !s.o.Enabled {
		return errOff()
	}
	return nil
}

// errOff says that the installation does not permit AI.
func errOff() error {
	return plxerr.New(plxerr.AINotAllowed, "this installation does not permit AI; its operator turns it on with ai.enabled")
}

// failure turns a database error into what a caller understands.
func failure(err error, what string) error {
	var pg *pgconn.PgError
	switch {
	case errors.Is(err, pgx.ErrNoRows):
		return plxerr.New(plxerr.ResourceNotFound, "no such %s", what)
	case errors.As(err, &pg) && pg.Code == "23505":
		return plxerr.New(plxerr.ResourceExists, "there is such a %s already", what)
	}
	return fmt.Errorf("setup: %s: %w", what, err)
}

// parseID validates an identifier from a caller.
func parseID(s, what string) (pgtype.UUID, error) {
	id, err := storage.UUID(s)
	if err != nil {
		return pgtype.UUID{}, plxerr.New(plxerr.InvalidFormat, "the %s identifier is not valid", what)
	}
	return id, nil
}

const (
	// idleTimeout ends a call when the provider has been silent for so
	// long. A local model on a small machine reads a long prompt for minutes
	// before its first word.
	idleTimeout = 5 * time.Minute
	// bytesPerToken bounds what a provider may send for one token of an
	// answer: a streamed token arrives in a JSON envelope of its own.
	bytesPerToken = 1024
	// answerOverhead is what an answer may have besides.
	answerOverhead = 1 << 20
)

// Connect returns a client for a target, with its credential. close releases
// its connections.
func (s *Service) Connect(ctx context.Context, organizationID string, t Target, lim limits.Set) (client *provider.Client, closeClient func(), err error) {
	if s.o.Transport == nil {
		return nil, nil, errors.New("setup: this process has no way to a provider")
	}
	var credential []byte
	err = s.inTx(ctx, organizationID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		id, err := parseID(t.ProviderID, "provider")
		if err != nil {
			return err
		}
		row, err := q.GetAIProvider(ctx, id)
		if err != nil {
			return failure(err, "AI provider")
		}
		if row.BaseUrl != t.BaseURL {
			return plxerr.New(plxerr.AIModelNotConfigured, "the provider was changed in the meantime")
		}
		credential, err = s.open(ctx, row)
		return err
	})
	if err != nil {
		return nil, nil, err
	}
	host, _ := hostOf(t.BaseURL)
	transport := s.o.Transport(host)
	client = provider.New(provider.Config{
		BaseURL: t.BaseURL, Credential: string(credential), Transport: transport, IdleTimeout: idleTimeout,
		ResponseBytes: answerOverhead + bytesPerToken*lim.Get(limits.AiOutputTokens),
	})
	return client, func() {
		if t, ok := transport.(interface{ CloseIdleConnections() }); ok {
			t.CloseIdleConnections()
		}
	}, nil
}
