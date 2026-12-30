// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package httpgw

import (
	"bytes"
	"encoding/json"
	"encoding/xml"
	"fmt"
	"maps"
	"net/http"
	"net/url"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// render writes a screen in the operator's form and returns it with its
// content type.
func render(m profile.ReplyMapping, r adapter.Reply) ([]byte, string, error) {
	action, prefix := m.ContinueValue, m.ContinuePrefix
	if r.End {
		action, prefix = m.EndValue, m.EndPrefix
	}
	values := map[string]string{}
	if m.TextField != "" {
		values[m.TextField] = r.Text
	}
	if m.ActionField != "" {
		values[m.ActionField] = action
	}
	var (
		body []byte
		kind string
		err  error
	)
	switch m.Format {
	case "text":
		body, kind = []byte(prefix+r.Text), "text/plain; charset=utf-8"
	case "form":
		form := url.Values{}
		for name, v := range values {
			form.Set(name, v)
		}
		body, kind = []byte(form.Encode()), "application/x-www-form-urlencoded"
	case "json":
		body, err = json.Marshal(values)
		kind = "application/json"
	case "xml":
		body, err = renderXML(m.Root, values)
		kind = "application/xml; charset=utf-8"
	}
	if err != nil {
		return nil, "", fmt.Errorf("httpgw.render: %w", err)
	}
	if m.ContentType != "" {
		kind = m.ContentType
	}
	return body, kind, nil
}

func renderXML(root string, values map[string]string) ([]byte, error) {
	var b bytes.Buffer
	b.WriteString(xml.Header)
	enc := xml.NewEncoder(&b)
	start := xml.StartElement{Name: xml.Name{Local: root}}
	if err := enc.EncodeToken(start); err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	for _, name := range slices.Sorted(maps.Keys(values)) {
		child := xml.StartElement{Name: xml.Name{Local: name}}
		if err := enc.EncodeElement(values[name], child); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
	}
	if err := enc.EncodeToken(start.End()); err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	if err := enc.Flush(); err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return b.Bytes(), nil
}

// write sends a screen; a reply that cannot be written is a server error.
func (g *Gateway) write(w http.ResponseWriter, r adapter.Reply) {
	body, kind, err := render(g.mapping.Reply, r)
	if err != nil {
		g.logger.Error("gateway reply not written", "adapter", g.id)
		w.WriteHeader(http.StatusInternalServerError)
		return
	}
	for name, v := range g.mapping.Reply.Headers {
		w.Header().Set(name, v)
	}
	w.Header().Set("Content-Type", kind)
	_, _ = w.Write(body)
}
