// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package policy

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// wantInDoc fails for each text the repository's document does not hold.
func wantInDoc(t *testing.T, name string, texts ...string) {
	t.Helper()
	data, err := os.ReadFile(filepath.Join(repoRoot, filepath.FromSlash(name))) //nolint:gosec // G304: a repository path.
	if err != nil {
		t.Fatal(err)
	}
	for _, text := range texts {
		if !strings.Contains(string(data), text) {
			t.Errorf("%s lacks %q", name, text)
		}
	}
}

// Verifies: USSD-009.
// The onboarding guide says what to request, how to fill in and test each
// profile, which acceptance tests to run and how to reach production.
func TestUssdOperatorGuide_USSD_009(t *testing.T) {
	t.Parallel()
	wantInDoc(t, "docs/guides/ussd-operators.md",
		"## 1. What to request", "## 3. Filling in a profile", "### Testing a profile", "plux ussd adapters test",
		"`ethio-telecom-smpp`", "`ethio-telecom-http`", "`africastalking`", "`http-generic`", "generic SMPP",
		"## 5. Acceptance tests", "## 7. Going live", "## 8. Switching provider")
}

// Verifies: DEP-065.
// The deployment guide says how to keep sessions, user data, telemetry and
// backups inside a country, with Ethiopia as the worked example.
func TestUssdDataResidency_DEP_065(t *testing.T) {
	t.Parallel()
	wantInDoc(t, "docs/operations/data-residency.md",
		"## Sessions", "## User data", "## Telemetry", "## Backups", "## Ethiopia, worked example",
		"dataResidencyRegion: ET", "postgresql.cnpg.backup.endpoint")
	wantInDoc(t, "docs/operations/ussd.md", "(data-residency.md)")
}

// Verifies: DEP-066.
// Every case the requirement names has a runbook with its symptoms or
// steps, linked from the runbook index and the operations page.
func TestUssdRunbooks_DEP_066(t *testing.T) {
	t.Parallel()
	for name, texts := range map[string][]string{
		"ussd-provider-outage.md":    {"## Symptoms", "## Switching provider"},
		"ussd-smpp-bind.md":          {"## Symptoms", "## Fix"},
		"ussd-valkey-outage.md":      {"## Symptoms", "## Fix"},
		"ussd-key-backend.md":        {"## Symptoms", "## Fix"},
		"ussd-runtime-revocation.md": {"## Steps", "## Check"},
		"ussd-sim-swap-outage.md":    {"## Symptoms", "## Steps"},
		"ussd-push-abuse.md":         {"## Symptoms", "## Steps"},
		"ussd-sms-cost-spike.md":     {"## Symptoms", "## Fix"},
	} {
		wantInDoc(t, "docs/runbooks/"+name, texts...)
		wantInDoc(t, "docs/runbooks/README.md", "("+name+")")
		wantInDoc(t, "docs/operations/ussd.md", "(../runbooks/"+name+")")
	}
}
