// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/observability"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// oneToken authenticates the bearer token "plux_pat_ok" and nothing else.
type oneToken struct{}

func (oneToken) AuthenticateSession(context.Context, string) (auth.Identity, error) {
	return auth.Identity{}, errors.New("no sessions here")
}

func (oneToken) AuthenticateSessionQuietly(context.Context, string) (auth.Identity, error) {
	return auth.Identity{}, errors.New("no sessions here")
}

func (oneToken) AuthenticateToken(_ context.Context, secret string) (auth.Identity, error) {
	if secret != "plux_pat_ok" { //nolint:gosec // a test value
		return auth.Identity{}, errors.New("unknown token")
	}
	return auth.Identity{Kind: auth.KindToken, ID: "t1", OrganizationID: "o"}, nil
}

// apps answers GetApp and ListApps with nothing.
type apps struct {
	pluxv1connect.UnimplementedAppServiceHandler
}

func (apps) GetApp(context.Context, *connect.Request[pluxv1.GetAppRequest]) (*connect.Response[pluxv1.GetAppResponse], error) {
	return connect.NewResponse(&pluxv1.GetAppResponse{}), nil
}

func (apps) ListApps(context.Context, *connect.Request[pluxv1.ListAppsRequest]) (*connect.Response[pluxv1.ListAppsResponse], error) {
	return connect.NewResponse(&pluxv1.ListAppsResponse{}), nil
}

// Verifies: SRV-065.
// A signed-in caller is counted against its own allowance, not its
// address's: the people behind one address (an office behind one NAT) do
// not share the address's calls a minute, while calls made without a
// verified credential still spend them (systematic audit AUD-API-01,
// ADR-0114).
func TestSignedInCallsDoNotSpendTheAddressAllowance(t *testing.T) {
	t.Parallel()
	s, err := New(Deps{
		Config: testConfig(t, base), Log: discard(),
		Metrics: observability.NewMetrics(),
		Cache:   cache.NewMemory(nil),
	})
	if err != nil {
		t.Fatal(err)
	}
	public := map[string]bool{pluxv1connect.AppServiceListAppsProcedure: true}
	perPrincipal := api.RateLimiter{Window: time.Minute, Count: s.cache.Increment}
	authn := api.Authentication(oneToken{}, public, nil, perPrincipal, 100_000)
	path, handler := pluxv1connect.NewAppServiceHandler(apps{}, connect.WithInterceptors(s.Interceptors(authn)...))
	mux := http.NewServeMux()
	mux.Handle(path, handler)
	srv := httptest.NewServer(mux)
	defer srv.Close()
	client := pluxv1connect.NewAppServiceClient(srv.Client(), srv.URL)
	limit := s.limits.Get(limits.APIRequestsPerMinutePerAddress)

	for i := range limit + 5 {
		req := connect.NewRequest(&pluxv1.GetAppRequest{Id: "a"})
		req.Header().Set("Authorization", "Bearer plux_pat_ok")
		if _, err := client.GetApp(t.Context(), req); err != nil {
			t.Fatalf("signed-in call %d from one address of an allowance of %d: %v", i+1, limit, err)
		}
	}
	var refused error
	for range limit + 1 {
		if _, err := client.ListApps(t.Context(), connect.NewRequest(&pluxv1.ListAppsRequest{})); err != nil {
			refused = err
			break
		}
	}
	if connect.CodeOf(refused) != connect.CodeResourceExhausted {
		t.Errorf("calls without a credential beyond the address's %d: %v, want resource exhausted", limit, refused)
	}
}
