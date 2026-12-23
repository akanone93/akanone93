// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"os"
	"time"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/textmeter"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"

	"github.com/jackc/pgx/v5"
	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/config"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
	"github.com/nightCode42/plux3/backend/internal/ussd"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// buildShortCodes builds the control plane of short codes and the channel's
// settings (USSD-012 to USSD-014, CHN-024). The documents show it which
// plugins and pages an app offers on the channel.
func buildShortCodes(db *storage.DB, log *audit.Log, ids routing.IDs, ten *tenancy.Service, docs *document.Service, releases *release.Service) (*routing.Service, error) {
	var changed func(context.Context, pgx.Tx, string, string) error
	if releases != nil {
		changed = releases.RoutesChanged
	}
	s, err := routing.New(routing.Options{
		DB: db, Audit: log, IDs: ids, Drafts: docs, Changed: changed,
		Limits: func(ctx context.Context, tx pgx.Tx, org string) (limits.Set, error) {
			return ten.Effective(ctx, tx, org, "", "") //nolint:wrapcheck // a domain error
		},
	})
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	return s, nil
}

// buildConnections builds the control plane of the connections to operators
// (USSD-002, USSD-010). The installation's data-residency region decides
// which of them carry a warning (USSD-037).
func buildConnections(k *serviceKit, ten *tenancy.Service) (*connections.Service, error) {
	s, err := connections.New(connections.Options{
		DB: k.db, Audit: k.log, IDs: k.gen, Crypter: k.backend, Approvals: k.approvals,
		ResidencyRegion: k.cfg.USSD.DataResidencyRegion, AllowSimulator: k.cfg.USSD.AllowSimulator,
		Limits: func(ctx context.Context, tx pgx.Tx, org string) (limits.Set, error) {
			return ten.Effective(ctx, tx, org, "", "") //nolint:wrapcheck // a domain error
		},
	})
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	return s, nil
}

// openUSSD connects the ussd role with its own database user. Without one the
// role shares the connections of the process, which only a process that also
// runs the api role may do. It returns nil when the process does not run the
// role.
func openUSSD(ctx context.Context, cfg *config.Config, log *slog.Logger, shared *storage.DB, closers *closeStack) (*storage.DB, error) {
	if !cfg.Has(config.RoleUSSD) {
		return nil, nil //nolint:nilnil // no role, no database
	}
	if cfg.USSD.DatabaseURL == "" {
		return shared, nil
	}
	db, err := storage.Open(ctx, storage.Options{
		URL: cfg.USSD.DatabaseURL.Value(), MaxConnections: cfg.Database.MaxConnections,
		ConnectTimeout: 15 * time.Second, Log: log,
	})
	if err != nil {
		return nil, fmt.Errorf("server: the database of the ussd role: %w", err)
	}
	closers.push(db.Close)
	return db, nil
}

// buildUSSD prepares the ussd role on its database (USSD-001).
//
// The session engine and the configured connections are not part of the role
// yet: it runs with no adapter, and with a handler that ends every session as
// unavailable.
func (s *Server) buildUSSD(db *storage.DB) error {
	u := s.cfg.USSD
	routes, err := routing.NewResolver(db, audit.NewLog(NewIDs(), nil), nil)
	if err != nil {
		return fmt.Errorf("server: ussd: %w", err)
	}
	tlsConfig, err := gatewayTLS(u.TLS)
	if err != nil {
		return err
	}
	var reg prometheus.Registerer
	if s.metrics != nil {
		reg = s.metrics.Registry()
	}
	role, err := ussd.New(ussd.Options{
		Listen: u.Listen, TLS: tlsConfig,
		Handler: noSessions{routes: routes}, Adapters: noAdapters{},
		DrainTimeout: u.DrainTimeout.Duration(),
		// The customers' APIs have their time on top of Plux's own (USSD-019).
		ResponseBudget: time.Duration(s.limits.Get(limits.UssdResponseBudget)+s.limits.Get(limits.UssdAPIBudget)) * time.Millisecond,
		MaxBody:        s.limits.Get(limits.UssdGatewayRequestBytes),
		Probes:         s.ussdProbes(),
		Log:            s.log.With("component", "ussd"),
		Registerer:     reg,
	})
	if err != nil {
		return fmt.Errorf("server: %w", err)
	}
	if db != s.db {
		s.health.Register("ussdPostgres", db.Ping)
	}
	s.health.Register("ussd", role.Ready)
	s.components = append(s.components, role)
	return nil
}

// ussdProbes returns the health endpoints for the role's listener when the
// process has no other one to serve them on.
func (s *Server) ussdProbes() http.Handler {
	if s.cfg.ServesHTTP() {
		return nil
	}
	mux := http.NewServeMux()
	mux.HandleFunc("GET /livez", s.health.Live)
	mux.HandleFunc("GET /readyz", s.health.Ready)
	return mux
}

// gatewayTLS returns the TLS configuration of the listener the operators
// call, or nil for a plaintext one. A certificate a gateway presents must
// verify; the gateway's adapter then decides whether it needs one, because
// some providers sign their requests instead (USSD-011).
func gatewayTLS(t config.USSDTLS) (*tls.Config, error) {
	if t.CertFile == "" {
		return nil, nil //nolint:nilnil // the configuration allows a plaintext listener outside production
	}
	c, err := httpx.ServerTLS(httpx.ServerTLSOptions{CertFile: t.CertFile, KeyFile: t.KeyFile})
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	if t.ClientCAFile == "" {
		return c, nil
	}
	pem, err := os.ReadFile(t.ClientCAFile)
	if err != nil {
		return nil, fmt.Errorf("server: ussd: read the gateways' certificate authorities: %w", err)
	}
	c.ClientCAs = x509.NewCertPool()
	if !c.ClientCAs.AppendCertsFromPEM(pem) {
		return nil, errors.New("server: ussd.tls.clientCAFile holds no certificate")
	}
	c.ClientAuth = tls.VerifyClientCertIfGiven
	return c, nil
}

// noAdapters is a source without a connection.
type noAdapters struct{}

// Adapters returns none.
func (noAdapters) Adapters(context.Context) ([]ussd.Configured, error) { return nil, nil }

// noSessions records a dial that proves a short code and ends every session
// with PLX-4501, for which an adapter shows its neutral text.
type noSessions struct{ routes *routing.Resolver }

// HandleUSSD ends the session.
func (h noSessions) HandleUSSD(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	if e.Kind == adapter.EventBegin {
		if _, err := h.routes.Resolve(ctx, routing.Dial{Adapter: e.Adapter, Code: e.ShortCode, SubCode: e.SubCode}); err != nil {
			return adapter.Reply{}, err //nolint:wrapcheck // a domain error
		}
	}
	return adapter.Reply{}, unavailableSession()
}

// HandleDelivery refuses the report of a message nobody sent.
func (noSessions) HandleDelivery(context.Context, adapter.DeliveryReport) error {
	return unavailableSession()
}

// unavailableSession is the refusal of a process without a session engine.
func unavailableSession() error {
	return plxerr.New(plxerr.TextSessionStateUnavailable, "this process keeps no sessions")
}

// buildUssdTelemetry serves the metering and the test numbers of the text
// channels (CHN-030, USSD-038).
func buildUssdTelemetry(k *serviceKit, ten *tenancy.Service) *api.UssdTelemetry {
	return &api.UssdTelemetry{
		Usage:    textmeter.NewPostgres(k.db, time.Now),
		PageSize: int(k.set.Get(limits.APIPageSize)),
		Numbers: &telemetry.Numbers{
			DB: k.db, Hash: telemetry.NumberHasher(k.backend), IDs: k.gen, Now: time.Now,
			Limits: func(ctx context.Context, tx pgx.Tx, org string) (limits.Set, error) {
				return ten.Effective(ctx, tx, org, "", "") //nolint:wrapcheck // a domain error
			},
		},
	}
}
