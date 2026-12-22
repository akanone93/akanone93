// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"bytes"
	"encoding/hex"
	"errors"
	"net/http"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/compiler/media"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
)

// servedKinds are the objects devices download directly, with the media
// type each is served as; "" serves an asset file with the media type it
// was stored with. Exports are fetched through the API.
var servedKinds = map[objects.Kind]string{objects.KindBundle: bundle.MediaType, objects.KindDelta: release.DeltaMediaType, objects.KindAsset: ""}

// objectAccess decides who the object of a request is served to;
// api.ObjectAccess is one.
type objectAccess interface {
	Decide(w http.ResponseWriter, r *http.Request, kind objects.Kind, sum []byte) api.ObjectAudience
}

// objectHandler serves bundles, deltas and asset files by their content
// address (DEP-041, AST-001) to those access lets have them; without one,
// to nobody. The address is the hash of the bytes, so a response never
// changes: a public one is cacheable for ever, one served to its caller
// alone is never stored, and both support range requests (REL-024). What a
// device downloads is verified against the signed manifest, or for an asset
// against the hash its signed bundle lists, never trusted.
func (s *Server) objectHandler(access objectAccess) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		key := strings.TrimPrefix(r.URL.Path, release.ObjectsPath)
		mediaType, ok := served(key)
		if objects.ValidKey(key) != nil || !ok {
			objectNotFound(w, r)
			return
		}
		audience := decide(access, w, r, key)
		if audience == api.ObjectAnswered {
			return
		}
		if audience != api.ObjectAnyone && audience != api.ObjectCaller {
			objectNotFound(w, r)
			return
		}
		data, info, err := s.objects.Get(r.Context(), key)
		if errors.Is(err, objects.ErrNotFound) {
			objectNotFound(w, r)
			return
		}
		if err != nil {
			w.Header().Set("Cache-Control", privateObject)
			http.Error(w, "the object store is unavailable", http.StatusServiceUnavailable)
			return
		}
		h := w.Header()
		h.Set("Cache-Control", publicObject)
		if audience == api.ObjectCaller {
			h.Set("Cache-Control", privateObject)
		}
		h.Set("ETag", `"`+key[strings.LastIndexByte(key, '/')+1:]+`"`)
		if mediaType == "" {
			mediaType = assetMediaType(info.MediaType, data)
		}
		h.Set("Content-Type", mediaType)
		h.Set("X-Content-Type-Options", "nosniff")
		h.Set("Content-Security-Policy", objectPolicy)
		http.ServeContent(w, r, "", info.ModTime, bytes.NewReader(data))
	})
}

// How long an object may be kept by whoever sees the response: for ever
// when it is public, not at all when it was served to one caller or refused.
const (
	publicObject  = "public, max-age=31536000, immutable"
	privateObject = "private, no-store"
)

// decide asks access about a valid key; without one nobody may have the
// object.
func decide(access objectAccess, w http.ResponseWriter, r *http.Request, key string) api.ObjectAudience {
	kind, _, _ := strings.Cut(key, "/")
	sum, err := hex.DecodeString(key[strings.LastIndexByte(key, '/')+1:])
	if access == nil || err != nil {
		return api.ObjectNobody
	}
	return access.Decide(w, r, objects.Kind(kind), sum)
}

// objectNotFound is the one answer for an object that does not exist and
// for one the caller may not have, so that nobody learns which it is. It
// is not cacheable: the next caller, or this one with a credential, may be
// served the object.
func objectNotFound(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Cache-Control", privateObject)
	http.NotFound(w, r)
}

// objectPolicy is the Content-Security-Policy of every served object. An
// uploaded SVG is served as image/svg+xml, which a browser opened on it
// would run as a document on this server's origin, the origin of the
// step-up page; sandboxed, with nothing to load, its script never runs
// and it has no origin to act for. A device or an <img> reading the
// bytes is unaffected.
const objectPolicy = "default-src 'none'; style-src 'unsafe-inline'; sandbox"

// served returns the media type a key devices may download is served
// with ("" for the stored one) and whether they may download it.
func served(key string) (string, bool) {
	kind, _, _ := strings.Cut(key, "/")
	mediaType, ok := servedKinds[objects.Kind(kind)]
	return mediaType, ok
}

// assetMediaType is the media type an asset file is served with: the one
// it was stored with, or, from a store that keeps none (the filesystem
// backend), the one its bytes show, as at upload.
func assetMediaType(stored string, data []byte) string {
	if stored != "" {
		return stored
	}
	if t, err := media.Sniff(data); err == nil {
		return t
	}
	return "application/octet-stream"
}
