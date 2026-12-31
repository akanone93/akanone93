// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package operators

import (
	"context"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/netip"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/africastalking"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/httpgw"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/securelink"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// The kinds of adapters, as a profile names them.
const (
	kindHTTP           = "http"
	kindAfricasTalking = "africastalking"
	kindSMPP           = "smpp"
	kindSimulator      = "simulator"
	kindSecureLink     = "securelink"
)

var (
	// errSimulator is for a simulated operator where there may be none.
	errSimulator = errors.New("operators: simulated operators are switched off")
	// errUndelivered is for secrets the api role did not hand out.
	errUndelivered = errors.New("operators: the secrets of the connection were not delivered")
	// errSince is for secrets of another version than the settings that were
	// read just before.
	errSince = errors.New("operators: the connection has changed while it was read")
)

// build makes the adapter of a row. No error of it holds a secret.
func (s *Set) build(ctx context.Context, id string, row dbgen.ListEnabledUssdAdaptersRow) (a adapter.Adapter, country string, own sessions.OwnGateway, err error) {
	if row.Kind == kindSimulator && !s.o.AllowSimulator {
		return nil, "", own, errSimulator
	}
	p, err := profile.Lookup(row.Profile)
	if err != nil {
		return nil, "", own, fmt.Errorf("operators: %w", err)
	}
	cfg := adapter.Config{ID: id, Networks: row.AllowedNetworks, Logger: s.o.Log, Now: s.o.Now}
	if err := json.Unmarshal(row.Values, &cfg.Values); err != nil {
		return nil, "", own, errors.New("operators: the settings of the connection are not readable")
	}
	country = p.CountryOf(cfg.Values)
	if row.Kind == kindSecureLink {
		own = sessions.OwnGateway{Secrets: true, Purpose: cfg.Values[securelink.PurposeValue], Application: cfg.Values[securelink.ApplicationValue]}
	}
	if row.Kind == kindSimulator {
		return sim.New(cfg), country, own, nil
	}
	var version int64
	if cfg.Secrets, version, err = s.o.Secrets.ConnectionSecrets(ctx, runtimepb.ConnectionKind_CONNECTION_KIND_ADAPTER, id); err != nil {
		return nil, "", own, fmt.Errorf("%w: %w", errUndelivered, err)
	}
	if version != row.Version {
		return nil, "", own, errSince
	}
	switch row.Kind {
	case kindHTTP, kindAfricasTalking, kindSecureLink:
		a, err = s.called(row, cfg, p)
	case kindSMPP:
		a, err = s.bound(cfg, p)
	default:
		err = plxerr.New(plxerr.InvalidFormat, "this server has no adapter of the kind of the connection")
	}
	if err != nil {
		return nil, "", own, fmt.Errorf("operators: %w", err)
	}
	return a, country, own, nil
}

// called builds a connection that the operator calls over HTTP (USSD-004,
// USSD-006).
func (s *Set) called(row dbgen.ListEnabledUssdAdaptersRow, cfg adapter.Config, p profile.Profile) (adapter.Adapter, error) {
	if len(row.PathSecretHash) != sha256.Size {
		return nil, plxerr.New(plxerr.GatewayNotAuthenticated, "the connection has no address of its own")
	}
	var inner adapter.Served
	var err error
	switch row.Kind {
	case kindSecureLink:
		inner, err = securelink.New(cfg)
	case kindAfricasTalking:
		cfg.Client, err = httpx.NewClient(httpx.Options{
			Destination: httpx.KindUSSDProvider, Policy: s.policy(cfg.Networks),
			Timeout: time.Duration(s.o.Limits.Get(limits.UssdAPIBudget)) * time.Millisecond,
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // wrapped by build
		}
		inner, err = africastalking.New(cfg, africastalking.Options{Limits: s.o.Limits})
	default:
		inner, err = httpgw.New(cfg, httpgw.Options{Profile: p, Limits: s.o.Limits})
	}
	if err != nil {
		return nil, err //nolint:wrapcheck // wrapped by build
	}
	return &addressed{Served: inner, hash: row.PathSecretHash}, nil
}

// bound builds a connection to a message centre (USSD-005).
func (s *Set) bound(cfg adapter.Config, p profile.Profile) (adapter.Adapter, error) {
	dialer, err := httpx.GuardedDialer(httpx.KindUSSDOperator, s.policy(cfg.Networks))
	if err != nil {
		return nil, err //nolint:wrapcheck // wrapped by build
	}
	params, err := smpp.ParamsFromProfile(p, cfg.Values, cfg.Secrets)
	if err != nil {
		return nil, err //nolint:wrapcheck // wrapped by build
	}
	params.Dial = dialer.DialContext
	return smpp.New(cfg, params, s.o.Limits) //nolint:wrapcheck // wrapped by build
}

// policy lets a connection reach the public addresses and, of the private
// ones, those in its own networks: an operator is often behind a VPN. A range
// that is wider than a private one opens nothing (SEC-163).
func (s *Set) policy(networks []netip.Prefix) httpx.Policy {
	out := s.o.Policy
	out.Allow = slices.Clone(out.Allow)
	for _, n := range networks {
		if slices.ContainsFunc(httpx.PrivateNetworksPolicy().Allow, func(private netip.Prefix) bool {
			return n.Bits() >= private.Bits() && private.Contains(n.Addr())
		}) {
			out.Allow = append(out.Allow, n)
		}
	}
	return out
}

// addressed is a connection the operator calls at an address with a secret
// part.
type addressed struct {
	adapter.Served

	hash []byte
}

// HTTPHandler compares the secret of the address before anything else of a
// request is read. A caller without it learns only that there is nothing.
func (a *addressed) HTTPHandler(h adapter.Handler) http.Handler {
	inner := a.Served.HTTPHandler(h)
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		secret, _, _ := strings.Cut(strings.TrimPrefix(r.URL.Path, "/"), "/")
		sum := sha256.Sum256([]byte(secret))
		if subtle.ConstantTimeCompare(sum[:], a.hash) != 1 {
			w.WriteHeader(http.StatusNotFound)
			return
		}
		inner.ServeHTTP(w, r)
	})
}
