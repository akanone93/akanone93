// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// appVariables returns the app bundle's variables by name, each with its
// value's string form per environment key.
func appVariables(t *testing.T, b *bundle.Bundle) map[string]map[string]string {
	t.Helper()
	strs := stringsOf(t, b)
	out := map[string]map[string]string{}
	for i := range b.Sections {
		if b.Sections[i].Kind != bundle.SectionSchemas {
			continue
		}
		sch := fbs.GetRootAsSchemas(b.Sections[i].Data, 0)
		var p fbs.Param
		for j := range sch.VariablesLength() {
			sch.Variables(&p, j)
			values := map[string]string{}
			var ev fbs.EnvironmentValue
			for k := range p.EnvironmentValuesLength() {
				p.EnvironmentValues(&ev, k)
				v := ev.Value(nil)
				values[strs(ev.Environment())] = strs(v.S())
			}
			out[strs(p.Name())] = values
		}
	}
	return out
}

// TestVariablesCarryEveryEnvironmentsValue checks that the app bundle
// carries each app variable's value in every environment of app.json:
// environment variables are compiled into bundles (GOV-010, ADR-0061), and
// a release is built once and promoted unchanged (REL-004), so the runtime
// reads its configured environment's (build log row 364).
// Verifies: GOV-010, DAT-003, REL-004.
func TestVariablesCarryEveryEnvironmentsValue(t *testing.T) {
	t.Parallel()
	res := Compile(project(t, dataDir), DefaultOptions())
	onlyRaised(t, res)
	vars := appVariables(t, readAll(t, res)[0])
	want := map[string]map[string]string{
		"apiBaseUrl": {"production": "https://api.example.com/v1", "staging": "https://staging.api.example.com/v1"},
		"graphUrl":   {"production": "https://graph.example.org", "staging": "https://staging.example.org"},
	}
	for name, envs := range want {
		for env, v := range envs {
			if got := vars[name][env]; got != v {
				t.Errorf("variable %s in %s is %q, want %q", name, env, got, v)
			}
		}
	}
}

// TestSensitiveVariableHasNoValues checks that a variable declared
// sensitive is refused a value in the bundle: secrets never appear in
// bundles (DAT-003, SEC-107); a value that must stay secret is a
// server-held configuration value (DAT-090).
// Verifies: DAT-003.
func TestSensitiveVariableHasNoValues(t *testing.T) {
	t.Parallel()
	m := project(t, dataDir)
	edit(t, m, "app.json", func(doc map[string]any) {
		vars, _ := doc["variables"].([]any)
		doc["variables"] = append(vars, map[string]any{"name": "partnerKey", "type": "string", "sensitive": true})
		envs, _ := doc["environments"].([]any)
		env, _ := envs[0].(map[string]any)
		values, _ := env["values"].(map[string]any)
		values["partnerKey"] = "not-a-real-key"
	})
	res := compileFS(m)
	wantDiag(t, res, plxerr.SecretLikeValue, "app.json", "/environments/0/values/partnerKey")
}

// TestVariableValuesAreLinted checks that every string a variable's value
// carries into the bundle, a list's items and a map's entries included, is
// checked like every other bundled literal: a credential-like value
// (PLX-1500) or a cleartext URL (PLX-1502) is refused, since bundles are
// readable on devices (DAT-003, SEC-107).
// Verifies: DAT-003, SEC-107.
func TestVariableValuesAreLinted(t *testing.T) {
	t.Parallel()
	m := project(t, dataDir)
	edit(t, m, "app.json", func(doc map[string]any) {
		vars, _ := doc["variables"].([]any)
		doc["variables"] = append(vars,
			map[string]any{"name": "mirrors", "type": "list<string>"},
			map[string]any{"name": "headers", "type": "map<string,string>"})
		envs, _ := doc["environments"].([]any)
		env, _ := envs[0].(map[string]any)
		values, _ := env["values"].(map[string]any)
		values["apiBaseUrl"] = "AKIA" + "ABCDEFGHIJKLMNOP"
		values["mirrors"] = []any{"https://a.example.com", "http://b.example.com"}
		values["headers"] = map[string]any{"x-key": "AKIA" + "QRSTUVWXYZ012345"}
	})
	res := compileFS(m)
	wantDiag(t, res, plxerr.SecretLikeValue, "app.json", "/environments/0/values/apiBaseUrl")
	wantDiag(t, res, plxerr.InsecureURL, "app.json", "/environments/0/values/mirrors/1")
	wantDiag(t, res, plxerr.SecretLikeValue, "app.json", "/environments/0/values/headers/x-key")
}
