// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

const templates = `[
	{"id": "01f0c450-6c00-7000-8000-000000000801", "key": "count", "params": [
		{"id": "01f0c450-6c00-7000-8000-000000000811", "name": "count", "type": "int", "required": true}],
	 "text": {"$t": "01f0c450-6c00-7000-8000-000000000701", "args": {"count": {"$expr": "params.count"}}}},
	{"id": "01f0c450-6c00-7000-8000-000000000802", "key": "code", "params": [
		{"id": "01f0c450-6c00-7000-8000-000000000812", "name": "code", "type": "string?", "sensitive": true}],
	 "text": {"$expr": "\"Code: \" + (params.code ?? \"none\")"}}
]`

func openTestTemplates(t *testing.T) *Templates {
	t.Helper()
	m := stateProject(t)
	editDoc(t, m, appFile, func(doc map[string]any) {
		doc["capabilities"] = parse[map[string]any](t, `{"messaging": ["sms"]}`)
	})
	editDoc(t, m, pluginFile, func(doc map[string]any) {
		doc["smsTemplates"] = parse[[]any](t, templates)
		capabilities, _ := doc["capabilities"].(map[string]any)
		if capabilities == nil {
			capabilities = map[string]any{}
		}
		capabilities["messaging"] = []any{"sms"}
		doc["capabilities"] = capabilities
	})
	src := compile(t, fstest.MapFS(m))
	out, err := OpenTemplates(src.App, src.Plugins[0], "production", Options{Features: everyFeature})
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// Verifies: CHN-027. The server writes a declared template in the reader's
// language, whether or not the plugin is on a text channel.
func TestTemplates_CHN_027(t *testing.T) {
	t.Parallel()
	templates := openTestTemplates(t)
	if got := templates.Messaging(); !slices.Equal(got, []string{"sms"}) {
		t.Errorf("messaging = %v", got)
	}
	for _, c := range []struct {
		name, key, locale, params, want string
		sensitive                       bool
	}{
		{name: "default language", key: "count", params: `{"count": 2}`, want: "2 notes"},
		{name: "another language", key: "count", locale: "am", params: `{"count": 1}`, want: "1 ማስታወሻ"},
		{name: "a language the app lacks", key: "count", locale: "fr", params: `{"count": 1}`, want: "1 note"},
		{name: "no parameters", key: "code", want: "Code: none"},
		{name: "a sensitive one", key: "code", params: `{"code": "73519"}`, want: "Code: 73519", sensitive: true},
	} {
		got, err := templates.Render(c.key, c.locale, []byte(c.params), time.Unix(0, 0))
		if err != nil {
			t.Errorf("%s: %v", c.name, err)
			continue
		}
		if got.Text != c.want || got.Sensitive != c.sensitive {
			t.Errorf("%s: %+v, want %q", c.name, got, c.want)
		}
	}
	for _, c := range []struct{ name, key, params string }{
		{"no such template", "other", ""},
		{"a missing parameter", "count", ""},
		{"another type", "count", `{"count": "secret-71"}`},
		{"an undeclared one", "count", `{"count": 1, "text": "secret-71"}`},
		{"no object", "count", `["secret-71"]`},
		{"null", "count", `null`},
	} {
		_, err := templates.Render(c.key, "en", []byte(c.params), time.Unix(0, 0))
		wantCode(t, err, plxerr.SMSTemplateInvalid)
		if err != nil && strings.Contains(err.Error(), "secret-71") {
			t.Errorf("%s: the error shows a value", c.name)
		}
	}
}
