// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"errors"
	"fmt"
	"os/exec"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/riverqueue/river/rivertype"

	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
)

// Verifies: AI-041, SRV-024.
// A request that has to wait goes back to the queue without using up an
// attempt; a failure stays one.
func TestSnoozeLater_AI_041(t *testing.T) {
	t.Parallel()
	err := snoozeLater(fmt.Errorf("run: %w", proposal.Later{After: 7 * time.Second}))
	if snooze, ok := errors.AsType[*rivertype.JobSnoozeError](err); !ok || snooze.Duration != 7*time.Second {
		t.Errorf("a request that waits: %v", err)
	}
	failed := errors.New("no database")
	if !errors.Is(snoozeLater(failed), failed) || snoozeLater(nil) != nil {
		t.Error("other errors must pass through")
	}
}

// Verifies: AI-041, OBS-002.
// The results a metric counts are a closed set: a status, or the reason of
// the error, never a text.
func TestAIResultsAreAClosedSet_AI_041(t *testing.T) {
	t.Parallel()
	for want, o := range map[string]proposal.Outcome{
		"ready":             {Status: proposal.Ready},
		"cancelled":         {Status: proposal.Cancelled},
		"failed":            {Status: proposal.Failed, Code: "the model said something odd"},
		"ai_output_invalid": {Status: proposal.Failed, Code: "PLX-9001"},
	} {
		if got := aiResult(o); got != want {
			t.Errorf("%+v is counted as %q, want %q", o, got, want)
		}
	}
}

// Verifies: AI-044.
// AI serves development only. The packages of AI generation are used by the
// API that serves people and by the assembly of the server, and by nothing
// else: neither the gateway, the device services, publishing, releases,
// approvals and functions, nor the compiler and the command line can reach a
// model, because they do not know the code that would.
func TestOnlyAuthoringReachesAModel_AI_044(t *testing.T) {
	t.Parallel()
	goTool, err := exec.LookPath("go")
	if err != nil {
		t.Skip("the go tool is not on PATH")
	}
	const module = "github.com/nightCode42/plux3/backend"
	out, err := exec.CommandContext(context.Background(), goTool, "list", "-f", `{{.ImportPath}} {{join .Imports " "}}`, module+"/...").Output() //nolint:gosec // the go tool found on PATH, fixed arguments
	if err != nil {
		t.Fatalf("go list: %v", err)
	}
	allowed := []string{module + "/internal/api", module + "/internal/server"}
	packages, users := 0, 0
	for line := range strings.Lines(string(out)) {
		fields := strings.Fields(line)
		if len(fields) == 0 {
			continue
		}
		packages++
		from, imports := fields[0], fields[1:]
		if strings.HasPrefix(from, module+"/internal/ai/") || !slices.ContainsFunc(imports, func(p string) bool { return strings.HasPrefix(p, module+"/internal/ai/") }) {
			continue
		}
		users++
		if !slices.Contains(allowed, from) {
			t.Errorf("%s imports a package of AI generation", from)
		}
	}
	if packages < 50 || users != len(allowed) {
		t.Fatalf("%d packages were looked at and %d use AI; the check would prove nothing", packages, users)
	}
}
