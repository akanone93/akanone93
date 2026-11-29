// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api_test

import (
	"context"
	"net/http"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// addressChain is the order the server builds: the address allowance, then
// authentication, then the settlement of a call nobody verified. Every call
// comes from one address, whose allowance is two calls.
func addressChain(authn api.Around) (run func(procedure string, header http.Header) error, counts map[string]int64) {
	counts = map[string]int64{}
	limiter := api.RateLimiter{Window: time.Minute, Count: func(_ context.Context, key string, _ time.Duration) (int64, error) {
		counts[key]++
		return counts[key], nil
	}}
	chain := api.AddressAllowance(limiter, 2, func(api.Call) string { return "198.51.100.1" })
	if authn != nil {
		chain = api.Chain(chain, authn)
	}
	chain = api.Chain(chain, api.SettleAddress())
	return func(procedure string, header http.Header) error {
		return chain(context.Background(), api.Call{Procedure: procedure, Header: header, ResponseHeader: http.Header{}},
			func(context.Context) error { return nil })
	}, counts
}

func bearer(token string) http.Header {
	h := http.Header{}
	h.Set("Authorization", "Bearer "+token)
	return h
}

// Verifies: SRV-065.
// A verified caller spends its own allowance, never its address's; a call
// without a credential spends the address's; a call refused for its
// credential spends it too, so an address cannot guess credentials beyond
// its allowance (ADR-0114).
func TestAddressAllowanceCountsOnlyUnverifiedCalls(t *testing.T) {
	t.Parallel()
	limiter := api.RateLimiter{Window: time.Minute, Count: func(context.Context, string, time.Duration) (int64, error) { return 1, nil }}
	authn := api.Authentication(fakeAuthenticator{}, map[string]bool{"/public": true}, nil, limiter, 1000)

	run, counts := addressChain(authn)
	for i := range 5 {
		if err := run("/private", bearer("plux_pat_good")); err != nil {
			t.Fatalf("verified call %d: %v", i+1, err)
		}
	}
	if n := counts["rate:address:198.51.100.1"]; n != 0 {
		t.Errorf("verified calls spent %d of the address's allowance", n)
	}

	run, _ = addressChain(authn)
	for i := range 2 {
		if err := run("/public", nil); err != nil {
			t.Fatalf("public call %d: %v", i+1, err)
		}
	}
	if err := run("/public", nil); plxCode(err) != plxerr.RateLimited {
		t.Errorf("a third public call from the address: %v, want rate limited", err)
	}

	run, _ = addressChain(authn)
	for i := range 2 {
		if err := run("/private", bearer("plux_pat_bad")); plxCode(err) != plxerr.AuthenticationRequired {
			t.Fatalf("bad token %d: %v, want the refusal itself", i+1, err)
		}
	}
	if err := run("/private", bearer("plux_pat_bad")); plxCode(err) != plxerr.RateLimited {
		t.Errorf("a third bad token from the address: %v, want rate limited", err)
	}
	if err := run("/private", nil); plxCode(err) != plxerr.RateLimited {
		t.Errorf("a call without a credential after the allowance is spent: %v, want rate limited", err)
	}
}

// Verifies: SRV-065.
// A chain without authentication counts every call against its address,
// and a device token on a person's procedure is refused at the address's
// cost (ADR-0114).
func TestAddressAllowanceWithoutAuthenticationCountsEveryCall(t *testing.T) {
	t.Parallel()
	run, _ := addressChain(nil)
	for i := range 2 {
		if err := run("/any", nil); err != nil {
			t.Fatalf("call %d: %v", i+1, err)
		}
	}
	if err := run("/any", nil); plxCode(err) != plxerr.RateLimited {
		t.Errorf("a third call without authentication: %v, want rate limited", err)
	}

	run, counts := addressChain(api.DeviceAuthentication(api.DeviceAuth{}))
	dpop := http.Header{}
	dpop.Set("Authorization", "DPoP token")
	if err := run("/plux.v1.AppService/ListApps", dpop); plxCode(err) != plxerr.PermissionDenied {
		t.Fatalf("a device token on a person's procedure: %v, want permission denied", err)
	}
	if n := counts["rate:address:198.51.100.1"]; n != 1 {
		t.Errorf("the refused device token spent %d of the address's allowance, want 1", n)
	}
}
