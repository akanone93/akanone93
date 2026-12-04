// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package telemetry

import (
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Verifies: SCH-012.
// Fields are flat, scalar, small and never named like sensitive data.
func TestCheckFields(t *testing.T) {
	t.Parallel()
	set := limits.Defaults()
	maxFieldsBytes, maxFields := set.Get(limits.TelemetryFieldBytes), set.Get(limits.TelemetryFieldsPerEvent)
	check := func(raw []byte) ([]byte, error) { return checkFields(raw, maxFieldsBytes, maxFields) }
	for _, ok := range []string{``, `{}`, `{"durationMs": 12, "outcome": "ok", "cached": true, "note": null}`} {
		if _, err := check([]byte(ok)); err != nil {
			t.Errorf("%s: %v", ok, err)
		}
	}
	for _, bad := range []string{
		`[]`, `null`, `{`, `{"a": {"b": 1}}`, `{"a": [1]}`, `{"Bad": 1}`, `{"userPassword": "x"}`, `{"authToken": "x"}`,
		`{"note": "` + strings.Repeat("x", maxText+1) + `"}`, `{"x": "` + strings.Repeat("y", int(maxFieldsBytes)) + `"}`,
		`{` + strings.Repeat(`"a`, 0) + manyFields(int(maxFields)) + `}`,
	} {
		if _, err := check([]byte(bad)); err == nil {
			t.Errorf("%.60s was accepted", bad)
		}
	}
	for name, want := range map[string]bool{"cardNumber": true, "PIN": true, "email": true, "route": false, "durationMs": false} {
		if Sensitive(name) != want {
			t.Errorf("Sensitive(%q) = %v", name, !want)
		}
	}
}

func manyFields(maxFields int) string {
	parts := make([]string, maxFields+1)
	for i := range parts {
		parts[i] = `"f` + strings.Repeat("a", i) + `": 1`
	}
	return strings.Join(parts, ",")
}
