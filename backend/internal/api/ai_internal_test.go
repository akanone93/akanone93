// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"testing"

	"connectrpc.com/connect"
	"google.golang.org/protobuf/reflect/protoreflect"

	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: AI-005.
// Every value of the wire enumerations has its meaning, so that a new state
// or task cannot reach Studio as "unspecified".
func TestEveryAIEnumValueIsMapped_AI_005(t *testing.T) {
	t.Parallel()
	mapped := map[protoreflect.EnumDescriptor]map[protoreflect.EnumNumber]bool{}
	see := func(e protoreflect.Enum) {
		d := e.Descriptor()
		if mapped[d] == nil {
			mapped[d] = map[protoreflect.EnumNumber]bool{}
		}
		mapped[d][e.Number()] = true
	}
	for wire := range aiTasks {
		see(wire)
	}
	for wire := range aiPolicies {
		see(wire)
	}
	for _, wire := range aiStatuses {
		see(wire)
	}
	for _, wire := range aiStages {
		see(wire)
	}
	for _, wire := range aiTests {
		see(wire)
	}
	if len(mapped) != 5 {
		t.Fatalf("%d enumerations are mapped, want 5", len(mapped))
	}
	for d, seen := range mapped {
		for i := range d.Values().Len() {
			if v := d.Values().Get(i); v.Number() != 0 && !seen[v.Number()] {
				t.Errorf("%s is not mapped", v.FullName())
			}
		}
	}
	for _, task := range prompts.Tasks() {
		if aiTaskProto(task) == pluxv1.AiTask_AI_TASK_UNSPECIFIED {
			t.Errorf("the task %s has no wire value", task)
		}
	}
}

// Verifies: AI-004.
// People learn why AI did not do what they asked: none of its failures is
// reported as an internal error.
func TestEveryAIErrorHasAConnectCode_AI_004(t *testing.T) {
	t.Parallel()
	for code := plxerr.AIOutputInvalid; code <= plxerr.AIProviderAnswerInvalid; code++ {
		if ConnectCode(code) == connect.CodeInternal {
			t.Errorf("%s has no Connect code", code)
		}
	}
}
