// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
)

// Verifies: DEP-041, AST-001, SEC-053, DEV-010.
// Build log row 368, ADR-0117 "Who may download": an asset file no
// published, non-confidential release names (a draft's upload, a dev
// session's file, a confidential release's asset) is not served to a
// caller without credentials, is answered as a hash that does not exist
// would be, and is never cacheable as public.
func TestObjectHandlerRefusesUnpublishedAssets(t *testing.T) {
	t.Parallel()
	store, err := objects.NewFilesystem(t.TempDir(), "")
	if err != nil {
		t.Fatal(err)
	}
	upload := []byte("a draft's upload, in no release")
	sum := sha256.Sum256(upload)
	key, _ := objects.Key(objects.KindAsset, hex.EncodeToString(sum[:]))
	if _, err := store.Put(context.Background(), key, upload, "image/png"); err != nil {
		t.Fatal(err)
	}
	absent, _ := objects.Key(objects.KindAsset, hex.EncodeToString(make([]byte, 32)))
	s := &Server{objects: store}
	mux := http.NewServeMux()
	mux.Handle("GET /v1/objects/", s.objectHandler(audience(api.ObjectNobody)))
	mux.Handle("GET /undecided/", http.StripPrefix("/undecided", s.objectHandler(nil)))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)

	get := func(k string) (int, string, string) {
		r, _ := http.NewRequestWithContext(context.Background(), http.MethodGet, srv.URL+"/v1/objects/"+k, nil)
		res, err := http.DefaultClient.Do(r)
		if err != nil {
			t.Fatal(err)
		}
		body, _ := io.ReadAll(res.Body)
		_ = res.Body.Close()
		return res.StatusCode, res.Header.Get("Cache-Control"), string(body)
	}
	code, cache, body := get(key)
	wantCode, _, wantBody := get(absent)
	if code != wantCode || body != wantBody || code == http.StatusOK {
		t.Errorf("an unpublished asset without credentials: %d %q, want the answer for an absent hash: %d %q", code, body, wantCode, wantBody)
	}
	if strings.Contains(cache, "public") {
		t.Errorf("an unpublished asset is cacheable as public: %q", cache)
	}
	if cache != "private, no-store" {
		t.Errorf("a refusal may be kept: %q", cache)
	}
	r, _ := http.NewRequestWithContext(context.Background(), http.MethodGet, srv.URL+"/undecided/v1/objects/"+key, nil)
	res, err := http.DefaultClient.Do(r)
	if err != nil {
		t.Fatal(err)
	}
	_ = res.Body.Close()
	if res.StatusCode != http.StatusNotFound {
		t.Errorf("a server that cannot decide served the object: %d", res.StatusCode)
	}
}

// audience decides the same for every request; ObjectAnswered writes a
// refusal, as api.ObjectAccess does.
type audience api.ObjectAudience

func (a audience) Decide(w http.ResponseWriter, _ *http.Request, _ objects.Kind, _ []byte) api.ObjectAudience {
	if api.ObjectAudience(a) == api.ObjectAnswered {
		w.WriteHeader(http.StatusUnauthorized)
	}
	return api.ObjectAudience(a)
}

// Verifies: AST-001, DEP-041, REL-024, SEC-053.
// An object served because of its caller's credentials supports range
// requests like a public one, but no cache keeps it; a request that was
// refused gets the refusal and nothing of the object.
func TestObjectHandlerServesACallerPrivately(t *testing.T) {
	t.Parallel()
	store, err := objects.NewFilesystem(t.TempDir(), "")
	if err != nil {
		t.Fatal(err)
	}
	data := []byte("0123456789abcdef")
	sum := sha256.Sum256(data)
	key, _ := objects.Key(objects.KindAsset, hex.EncodeToString(sum[:]))
	if _, err := store.Put(context.Background(), key, data, "image/png"); err != nil {
		t.Fatal(err)
	}
	s := &Server{objects: store}
	get := func(to api.ObjectAudience) *httptest.ResponseRecorder {
		r := httptest.NewRequestWithContext(context.Background(), http.MethodGet, "/v1/objects/"+key, nil)
		r.Header.Set("Range", "bytes=4-7")
		w := httptest.NewRecorder()
		s.objectHandler(audience(to)).ServeHTTP(w, r)
		return w
	}
	w := get(api.ObjectCaller)
	if w.Code != http.StatusPartialContent || w.Body.String() != "4567" || w.Header().Get("Cache-Control") != "private, no-store" || w.Header().Get("ETag") == "" {
		t.Errorf("a caller's range: %d %q %v", w.Code, w.Body, w.Header())
	}
	if w := get(api.ObjectAnswered); w.Code != http.StatusUnauthorized || w.Body.Len() != 0 {
		t.Errorf("a refused request: %d %q", w.Code, w.Body)
	}
}
