// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"context"
	"encoding/json"
	"fmt"
	"hash"
	"io"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// draft is the whole draft of an app as one person reads it: its own
// documents and those of every plugin.
type draft struct {
	// files holds the contents by path, docs the documents without them.
	files map[string][]byte
	docs  map[string]document.Document
	// paths are the paths in order.
	paths []string
}

// draftPage is how many documents are read at once.
const draftPage = 100

// draft reads the draft of an app.
func (s *Service) draft(ctx context.Context, p auth.Principal, appID string) (*draft, error) {
	d := &draft{files: map[string][]byte{}, docs: map[string]document.Document{}}
	after := ""
	for {
		page, err := s.o.Drafts.ListAppDocuments(ctx, p, appID, after, draftPage, true)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		for _, doc := range page {
			d.files[doc.Path], doc.Content = doc.Content, nil
			d.docs[doc.Path] = doc
			d.paths = append(d.paths, doc.Path)
			after = doc.Path
		}
		if len(page) < draftPage {
			return d, nil
		}
	}
}

// id returns the identifier a document carries, or nothing.
func (d *draft) id(path string) string {
	var doc struct {
		ID string `json:"id"`
	}
	if json.Unmarshal(d.files[path], &doc) != nil {
		return ""
	}
	return doc.ID
}

// digest writes what the draft holds to h.
func (d *draft) digest(h hash.Hash) {
	for _, path := range d.paths {
		_, _ = fmt.Fprintf(h, "%q %s\n", path, d.docs[path].SHA256)
	}
}

// pluginOf returns the plugin whose draft a path belongs to, empty for the
// app's. A plugin without a document is known only if it is the one the
// request is about.
func (d *draft) pluginOf(path string, about document.Plugin) (string, error) {
	if doc, ok := d.docs[path]; ok {
		return doc.PluginID, nil
	}
	place, _ := schema.PlaceOf(path)
	if place.Plugin == "" {
		return "", nil
	}
	if place.Plugin == about.Key {
		return about.ID, nil
	}
	prefix := "plugins/" + place.Plugin + "/"
	for _, other := range d.paths {
		if strings.HasPrefix(other, prefix) {
			return d.docs[other].PluginID, nil
		}
	}
	return "", fmt.Errorf("proposal: no draft holds %s", path)
}

// write adds a line to a digest.
func write(w io.Writer, parts ...any) { _, _ = fmt.Fprintln(w, parts...) }
