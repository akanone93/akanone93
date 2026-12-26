// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package config

import (
	"strings"
	"testing"
)

// aiSource is a configuration with the ai role.
const aiSource = "ai:\n  enabled: true\n  egressAddr: \"egress:8444\"\n  internalTLS:\n    caFile: /ca.crt\n    certFile: /ai.crt\n    keyFile: /ai.key\n"

// Verifies: AI-001, SRV-008.
func TestTheAIRoleIsConfigured_AI_001(t *testing.T) {
	c, err := Parse([]byte(minimal), nil)
	if err != nil {
		t.Fatal(err)
	}
	if c.AI.Enabled || c.Egress.AI.ClientName != "plux-ai" || len(c.Egress.AI.PrivateHosts) != 0 || c.Retention.AIProposalDays != 30 {
		t.Errorf("AI is off by default and reaches nothing private: %+v, %+v", c.AI, c.Egress.AI)
	}
	role := withServer("  roles: [api, worker, ai]\n")
	if c, err = Parse([]byte(role+aiSource), nil); err != nil || !c.Has(RoleAI) || c.NoDataAccess() {
		t.Fatalf("got %v", err)
	}
	for _, tc := range []struct{ name, source, want string }{
		{"the role without AI", role + strings.Replace(aiSource, "enabled: true", "enabled: false", 1), "ai.enabled"},
		{"no way out", role + strings.Replace(aiSource, "egress:8444", "", 1), "ai.egressAddr"},
		{"no identity", role + "ai:\n  enabled: true\n  egressAddr: \"egress:8444\"\n", "ai.internalTLS"},
		{"a host without a port", minimal + "egress:\n  ai:\n    privateHosts: [\"ollama\"]\n", "egress.ai.privateHosts[0]"},
		{"a port that is none", minimal + "egress:\n  ai:\n    privateHosts: [\"ollama:99999\"]\n", "egress.ai.privateHosts[0]"},
		{"an address", minimal + "egress:\n  ai:\n    privateHosts: [\"a:1\", \"10.0.0.4:11434\"]\n", "egress.ai.privateHosts[1]"},
		{"capital letters", minimal + "egress:\n  ai:\n    privateHosts: [\"Ollama:11434\"]\n", "must be lower-case"},
		{"a list for nobody", minimal + "egress:\n  ai:\n    clientName: \"\"\n    privateHosts: [\"ollama:11434\"]\n", "egress.ai.clientName"},
		{"proposals that are never kept", minimal + "retention:\n  aiProposalDays: 0\n", "retention.aiProposalDays"},
	} {
		if _, err := Parse([]byte(tc.source), nil); err == nil || !strings.Contains(err.Error(), tc.want) {
			t.Errorf("%s: got %v, want %q", tc.name, err, tc.want)
		}
	}
}

// Verifies: AI-040.
func TestALocalModelIsOneTheOperatorLists_AI_040(t *testing.T) {
	e := EgressAI{PrivateHosts: []string{"ollama:11434", "models.internal:443"}}
	for url, want := range map[string]bool{
		"http://ollama:11434/v1": true, "http://OLLAMA:11434/v1": true, "https://models.internal/v1": true,
		"http://ollama/v1": false, "http://models.internal/v1": false, "https://api.example.com/v1": false, "": false, "::": false,
	} {
		if got := e.LocalModel(url); got != want {
			t.Errorf("%q: %v, want %v", url, got, want)
		}
	}
}

// Verifies: AI-040, SEC-105.
func TestAPrivateHostPrintsAWarning_AI_040(t *testing.T) {
	src := withServer("  roles: [egress]\n") + "egress:\n  listen: \":8444\"\n  ai:\n    privateHosts: [\"ollama:11434\"]\n" +
		"  internalTLS:\n    caFile: /ca.crt\n    certFile: /e.crt\n    keyFile: /e.key\n"
	c, err := Parse([]byte(src), nil)
	if err != nil {
		t.Fatal(err)
	}
	if w := c.Warnings(); len(w) != 1 || !strings.Contains(w[0], "ollama:11434") {
		t.Errorf("warnings %q", w)
	}
}
