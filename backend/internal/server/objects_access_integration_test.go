// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/storage/objects"
)

// Verifies: DEP-041, SEC-053, AST-001, DEP-030.
// The api role's own route: an upgraded installation serves a draft's
// upload as before until the enforcement starts, then answers as for an
// absent object, and as unavailable when the database does not answer.
func TestObjectRouteOfAnUpgradedInstallation(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	u := newUpgraded(t)
	s, err := New(Deps{Config: u.cfg, Log: discard(), DB: u.db, Objects: u.store, Cache: u.shared})
	if err != nil {
		t.Fatal(err)
	}
	if err := s.RegisterAPI(u.svc); err != nil {
		t.Fatal(err)
	}
	upload, err := objects.Key(objects.KindAsset, strings.Repeat("cd", 32))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := u.store.Put(ctx, upload, []byte("a draft's upload"), "image/png"); err != nil {
		t.Fatal(err)
	}
	get := func(ctx context.Context, h http.Header) *httptest.ResponseRecorder {
		w := httptest.NewRecorder()
		r := httptest.NewRequestWithContext(ctx, http.MethodGet, "/v1/objects/"+upload, nil)
		if h != nil {
			r.Header = h
		}
		s.mux.ServeHTTP(w, r)
		return w
	}
	if res := get(ctx, nil); res.Code != http.StatusOK || res.Body.String() != "a draft's upload" {
		t.Errorf("before the record is complete: %d %q, want the object as before", res.Code, res.Body)
	}
	if err := (&objectAccessWorker{svc: u.svc, log: discard()}).Work(ctx, nil); err != nil {
		t.Fatalf("Work: %v", err)
	}
	if res := get(ctx, nil); res.Code != http.StatusNotFound || strings.TrimSpace(res.Body.String()) != "404 page not found" {
		t.Errorf("once enforced: %d %q, want the answer of an absent object", res.Code, res.Body)
	}
	if res := get(ctx, http.Header{"Authorization": {"Bearer plux_pat_unknown"}}); res.Code != http.StatusUnauthorized {
		t.Errorf("an unknown access token: %d %q, want refused", res.Code, res.Body)
	}
	stopped, stop := context.WithCancel(ctx)
	stop()
	if res := get(stopped, nil); res.Code != http.StatusServiceUnavailable {
		t.Errorf("without the database: %d %q, want unavailable", res.Code, res.Body)
	}
}
