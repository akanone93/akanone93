// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler_test

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/compiler"
)

// Verifies: WGT-004, AI-004.
func TestActionsNameTheirRuntime_AI_004(t *testing.T) {
	for action, want := range map[string]string{
		"setState": "0.3.0", "callFlow": "0.3.0", "showSnackbar": "0.3.0", "dbInsert": "0.3.0", "navigate": "", "unknown": "",
	} {
		if got := compiler.ActionRuntime(action); got != want {
			t.Errorf("%s first runs on %q, want %q", action, got, want)
		}
	}
	if !compiler.RuntimeOlder("0.2.9", "0.10.0") || compiler.RuntimeOlder("1.0.0", "1.0.0") {
		t.Error("versions are compared by number")
	}
}
