// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"encoding/json"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// Templates are the SMS templates of one plugin version, ready to be written
// for a caller outside a text session, such as a device. They never change,
// and any number of callers use them at the same time.
type Templates struct {
	rel    *Release
	plugin *pluginModel
}

// OpenTemplates reads the SMS templates of a plugin with the app it was
// released with. Neither has to be enabled on a text channel, because any
// channel may send a template (CHN-027); each bundle is still compared with
// its hash before it is read (SEC-052). The caller names the environment,
// whose values a template may show.
func OpenTemplates(app, plugin Bundle, environment string, o Options) (*Templates, error) {
	rel, err := open(Source{App: app, Plugins: []Bundle{plugin}, Environment: environment}, o, true)
	if err != nil {
		return nil, err
	}
	return &Templates{rel: rel, plugin: rel.plugins[0]}, nil
}

// Messaging are the messaging capabilities the plugin declares, such as sms.
func (t *Templates) Messaging() []string { return slices.Clone(t.plugin.messaging) }

// Rendered is a template's message.
type Rendered struct {
	Text string
	// Sensitive says that a parameter declared as sensitive had a value.
	Sensitive bool
}

// Render writes a template in the language closest to locale. params is a
// JSON object of the parameters, or empty for none. A problem is PLX-2405,
// and names a parameter at most, never a value.
func (t *Templates) Render(key, locale string, params []byte, now time.Time) (Rendered, error) {
	m, ok := t.plugin.templates[key]
	if !ok {
		return Rendered{}, badTemplate("the plugin has no template %q in this version", shorten(key))
	}
	given, err := templateParams(m, params)
	if err != nil {
		return Rendered{}, err
	}
	s := blankSession(t.rel, clock{now: now}, locale, "")
	typed, err := s.checkParams("the template", m.params, given)
	if err != nil {
		// The problem names parameters and types only.
		_, detail, _ := strings.Cut(err.Error(), "the template: ")
		return Rendered{}, badTemplate("template %s: %s", key, shorten(detail))
	}
	out := Rendered{}
	for _, p := range m.params {
		out.Sensitive = out.Sensitive || (p.sensitive && typed[p.name] != nil)
	}
	v, err := eval(m.text, evalEnv{session: s, owner: &t.plugin.ownerModel}.with("params", typed))
	if err != nil {
		// The cause could show a value, so it is left out.
		return Rendered{}, badTemplate("the text of template %s could not be written with these parameters", key)
	}
	if out.Text, ok = v.(string); !ok || out.Text == "" {
		return Rendered{}, badTemplate("template %s has no text", key)
	}
	return out, nil
}

// templateParams reads the parameters with the types the template declares.
func templateParams(m *templateModel, params []byte) (pxl.Map, error) {
	raw := map[string]json.RawMessage{}
	if len(bytes.TrimSpace(params)) > 0 {
		if err := json.Unmarshal(params, &raw); err != nil || raw == nil {
			return nil, badTemplate("the parameters are not a JSON object")
		}
	}
	types := map[string]*pxl.Type{}
	for _, p := range m.params {
		types[p.name] = p.typ
	}
	out := pxl.Map{}
	for name, value := range raw {
		typ, declared := types[name]
		if !declared {
			return nil, badTemplate("template %s declares no parameter %q", m.key, shorten(name))
		}
		v, ok := typedJSON(typ, value)
		if !ok {
			return nil, badTemplate("template %s: parameter %s has another type", m.key, name)
		}
		out[name] = v
	}
	return out, nil
}

func badTemplate(format string, args ...any) error {
	return plxerr.New(plxerr.SMSTemplateInvalid, format, args...) //nolint:wrapcheck // A new Plux error.
}

// shorten cuts a name that came from outside for an error.
func shorten(s string) string {
	const most = 200
	if len(s) <= most {
		return s
	}
	return strings.ToValidUTF8(s[:most], "") + "…"
}

// clock is the host of a template: writing one reaches nothing but the time.
type clock struct {
	Host

	now time.Time
}

func (c clock) Now() time.Time { return c.now }
