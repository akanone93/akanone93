// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"net/http"
	"net/http/httptest"
	"path"
	"strings"
	"testing"
	"time"
)

// objectHash is the hex SHA-256 of content, as the object route names it.
func objectHash(content []byte) string {
	sum := sha256.Sum256(content)
	return hex.EncodeToString(sum[:])
}

// objectClients are clients of a server that answers every request with
// answer, signed in with a token and an organisation; waits records what a
// download waited.
func objectClients(t *testing.T, answer http.HandlerFunc) (cl *clients, notices *bytes.Buffer, waits *[]time.Duration) {
	t.Helper()
	srv := httptest.NewServer(answer)
	t.Cleanup(srv.Close)
	notices, waits = &bytes.Buffer{}, &[]time.Duration{}
	return &clients{ //nolint:gosec // G101: a test token.
		http: srv.Client(), server: srv.URL, token: "plux_pat_test", org: "o-1", notices: notices,
		wait: func(_ context.Context, d time.Duration) error {
			*waits = append(*waits, d)
			return nil
		},
	}, notices, waits
}

// Verifies: DEP-041, AST-001, CLI-003.
// A bundle and an asset file are asked for with the token and the
// organisation of every other call, on the object route of the server the
// person signed in to.
func TestObjectDownloadsCarryTheCredential(t *testing.T) {
	t.Parallel()
	asset := []byte("the bytes of an asset")
	bundle := assetBundle(t, nil)
	seen := map[string]http.Header{}
	cl, _, _ := objectClients(t, func(w http.ResponseWriter, r *http.Request) {
		seen[r.URL.Path] = r.Header.Clone()
		if strings.HasPrefix(r.URL.Path, "/v1/objects/bundles/") {
			_, _ = w.Write(bundle)
			return
		}
		_, _ = w.Write(asset)
	})
	h := objectHash(asset)
	if got, err := cl.downloadAsset(t.Context(), h); err != nil || !bytes.Equal(got, asset) {
		t.Fatalf("asset: %q %v", got, err)
	}
	// The bundle's own hash is checked after the download; any other one is refused by that check, not here.
	if _, err := cl.download(t.Context(), h); err == nil || !strings.Contains(err.Error(), "does not match its hash") {
		t.Fatalf("bundle: %v", err)
	}
	for _, kind := range []string{"assets", "bundles"} {
		hd, ok := seen["/v1/objects/"+kind+"/"+h[:2]+"/"+h]
		if !ok || hd.Get("Authorization") != "Bearer plux_pat_test" || hd.Get("X-Plux-Organization") != "o-1" {
			t.Errorf("%s: sent %v %v", kind, ok, hd)
		}
	}
}

// Verifies: DEP-041, SEC-021.
// Neither the token nor the organisation leaves the server's own origin: a
// redirect is not followed, wherever it points, and the error names where.
func TestObjectDownloadsFollowNoRedirect(t *testing.T) {
	t.Parallel()
	var elsewhere int
	other := httptest.NewServer(http.HandlerFunc(func(http.ResponseWriter, *http.Request) { elsewhere++ }))
	t.Cleanup(other.Close)
	h := objectHash([]byte("a"))
	for _, target := range []string{other.URL + "/bucket/a?sig=secret", "/v1/objects/assets/ff/" + h} {
		requests := 0
		cl, _, _ := objectClients(t, func(w http.ResponseWriter, r *http.Request) {
			requests++
			http.Redirect(w, r, target, http.StatusFound)
		})
		_, err := cl.downloadAsset(t.Context(), h)
		if err == nil || !strings.Contains(err.Error(), "redirect") || strings.Contains(err.Error(), "secret") {
			t.Errorf("%s: %v", target, err)
		}
		if requests != 1 {
			t.Errorf("%s: %d requests", target, requests)
		}
		if strings.HasPrefix(target, "http") && !strings.Contains(err.Error(), other.URL) {
			t.Errorf("the error does not name the other server: %v", err)
		}
	}
	if elsewhere != 0 {
		t.Errorf("the other server got %d requests", elsewhere)
	}
}

// Verifies: DEP-041, CLI-007.
// A 404 says the file may be missing or not readable, the same for both, and
// without a token how to sign in; a refused token is a missing credential.
func TestObjectDownloadRefusals(t *testing.T) {
	t.Parallel()
	h := objectHash([]byte("a"))
	status := http.StatusNotFound
	cl, _, waits := objectClients(t, func(w http.ResponseWriter, _ *http.Request) { w.WriteHeader(status) })
	if _, err := cl.downloadAsset(t.Context(), h); err == nil || !strings.Contains(err.Error(), h) ||
		!strings.Contains(err.Error(), "not found, or you may not read it") || strings.Contains(err.Error(), "plux login") {
		t.Errorf("404: %v", err)
	}
	cl.token = ""
	if _, err := cl.download(t.Context(), h); err == nil || !strings.Contains(err.Error(), "not found, or you may not read it") ||
		!strings.Contains(err.Error(), "plux login") {
		t.Errorf("404 signed out: %v", err)
	}
	status = http.StatusUnauthorized
	var auth authError
	if _, err := cl.downloadAsset(t.Context(), h); !errors.As(err, &auth) {
		t.Errorf("401: %v", err)
	}
	status = http.StatusBadGateway
	if _, err := cl.downloadAsset(t.Context(), h); err == nil || !strings.Contains(err.Error(), "502") {
		t.Errorf("502: %v", err)
	}
	if len(*waits) != 0 {
		t.Errorf("a refusal was waited for: %v", *waits)
	}
}

// Verifies: DEP-041, SRV-065.
// A 429 is waited out for the server's Retry-After, said once a wait, and the
// download goes on; a server that never lets it, or asks for hours, fails it.
func TestObjectDownloadWaitsOutTheRequestLimit(t *testing.T) {
	t.Parallel()
	asset := []byte("the bytes of an asset")
	h := objectHash(asset)
	requests, busy, after := 0, 2, "7"
	cl, notices, waits := objectClients(t, func(w http.ResponseWriter, r *http.Request) {
		requests++
		if requests <= busy {
			w.Header().Set("Retry-After", after)
			w.WriteHeader(http.StatusTooManyRequests)
			return
		}
		if path.Base(r.URL.Path) == h {
			_, _ = w.Write(asset)
		}
	})
	if got, err := cl.downloadAsset(t.Context(), h); err != nil || !bytes.Equal(got, asset) {
		t.Fatalf("after two 429: %q %v", got, err)
	}
	if len(*waits) != 2 || (*waits)[0] != 7*time.Second || strings.Count(notices.String(), "7s") != 2 {
		t.Errorf("waited %v, said %q", *waits, notices)
	}
	requests, busy = 0, 1<<30
	if _, err := cl.downloadAsset(t.Context(), h); err == nil || !strings.Contains(err.Error(), "429") || requests > 20 {
		t.Errorf("an endless 429: %v after %d requests", err, requests)
	}
	*waits, requests, after = nil, 0, "86400"
	if _, err := cl.downloadAsset(t.Context(), h); err == nil || requests != 1 || len(*waits) != 0 {
		t.Errorf("a day's wait: %v, %d requests, waited %v", err, requests, *waits)
	}
}

// Verifies: DEP-041.
// An interrupt ends a wait at once.
func TestObjectDownloadWaitEnds(t *testing.T) {
	t.Parallel()
	cl, _, _ := objectClients(t, func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Retry-After", "60")
		w.WriteHeader(http.StatusTooManyRequests)
	})
	cl.wait = nil
	ctx, cancel := context.WithTimeout(t.Context(), 200*time.Millisecond)
	defer cancel()
	start := time.Now()
	if _, err := cl.downloadAsset(ctx, objectHash([]byte("a"))); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("an ended wait: %v", err)
	}
	if time.Since(start) > 30*time.Second {
		t.Error("the wait went on after its end")
	}
}
