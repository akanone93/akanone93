// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"testing"
)

// Verifies: ACT-001, CHN-004.
func TestAGraphRunsItsSteps_ACT_001(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go": steps(say("a", `"a"`, `"next": "b"`), step("b", "kvGet", `{"key": "x"}`, `"onSuccess": "c"`), say("c", `"c"`)),
	}})
	st.press("go")
	st.wantLog("ac")
	st.wantProblems()
}
