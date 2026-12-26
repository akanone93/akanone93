// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package brief

import (
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/compiler"
)

// Verifies: AI-004.
func TestAnOldRuntimeIsNamedWithWhatItLacks_AI_004(t *testing.T) {
	of := func(app map[string]any) string { return (&Brief{app: app}).unsupported() }

	got := of(map[string]any{"minRuntimeVersion": "0.2.0"})
	for _, want := range []string{"runtime 0.2.0", "AmountInput", "setState", "showSnackbar", "forms", "format functions in expressions"} {
		if !strings.Contains(got, want) {
			t.Errorf("runtime 0.2.0 lacks %q, which is not said:\n%s", want, got)
		}
	}
	if strings.Contains(got, "guards") || strings.Contains(got, " Text,") {
		t.Errorf("runtime 0.2.0 has guards and Text:\n%s", got)
	}
	if got := of(map[string]any{"minRuntimeVersion": "0.5.0"}); strings.Contains(got, "actions") || !strings.Contains(got, "experiment variants") {
		t.Errorf("runtime 0.5.0 has every action, but no variants:\n%s", got)
	}
	for name, app := range map[string]map[string]any{
		"an app that raises its required features": {"minRuntimeVersion": "0.2.0", "requiredFeatures": "raise"},
		"an app on a runtime with everything":      {"minRuntimeVersion": "99.0.0"},
		"a project without an app":                 nil,
	} {
		if got := of(app); got != "" {
			t.Errorf("%s: %s", name, got)
		}
	}
}

// A new engine feature must be put in words here, unless it is an action or
// a widget of its own or a marker the compiler lists by itself.
//
// Verifies: AI-004.
func TestEveryEngineFeatureHasItsWords_AI_004(t *testing.T) {
	asActions := []string{"actions.control", "actions.flows", "device", "state.write"}
	for _, f := range compiler.EngineFeatures() {
		name, first := strings.CutSuffix(f.Name, ".v1")
		if f.Runtime == "" || !first || featureWords[name] != "" {
			continue
		}
		found := false
		for _, known := range asActions {
			found = found || known == name
		}
		if !found {
			t.Errorf("the engine feature %s has no words", f.Name)
		}
	}
}
