// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussdbench_test

import (
	"context"
	"encoding/json"
	"os"
	"slices"
	"strconv"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/testchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// wantStep is the budget of NFR-053.
const wantStep = 20 * time.Microsecond

// worker opens a session and returns what presses "Work" on it, which runs
// workSteps steps that do next to nothing and draws the screen again.
func worker(t testing.TB) func(context.Context) {
	t.Helper()
	x := executor(t, bankRelease(t))
	h, err := hosts{upstream: newUpstream(0)}.Host(t.Context(), textchan.Scope{Session: "s", Step: 1})
	if err != nil {
		t.Fatal(err)
	}
	r, err := x.Start(t.Context(), appID, "production", textchan.StartOptions{Plugin: "shop", Subject: "subject", Identity: textrt.Identity{Authenticated: true}}, h)
	if err != nil {
		t.Fatal(err)
	}
	// The second channel of the tests shows the whole screen's choices.
	text, err := testchan.Channel{}.Render(r.Screen(), 0, textchan.Budget{Chars: map[string]int{testchan.Encoding: 2000}})
	if err != nil {
		t.Fatal(err)
	}
	p := r.Screen().Prompt
	index := -1
	for i, c := range p.Choices {
		if c.Label == "Work" {
			index = i
		}
	}
	if index < 0 {
		t.Fatalf("there is no button to press:\n%s", text.Body)
	}
	return func(ctx context.Context) {
		if err := r.Reply(ctx, screen.Reply{Kind: screen.ReplyChoice, Index: index}); err != nil {
			t.Fatal(err)
		}
	}
}

// BenchmarkActionStep_NFR_053 reports the mean time of one action step.
//
// Verifies: NFR-053.
func BenchmarkActionStep_NFR_053(b *testing.B) {
	press := worker(b)
	b.ReportAllocs()
	for b.Loop() {
		press(b.Context())
	}
	b.ReportMetric(float64(b.Elapsed().Nanoseconds())/float64(b.N*workSteps), "ns/step")
}

// TestBenchActionStep_NFR_053 prints the percentiles of the time per step over
// many key presses and fails above the budget. A press includes drawing the
// screen once, spread over its steps, so the figure is an upper bound.
//
// Verifies: NFR-053.
func TestBenchActionStep_NFR_053(t *testing.T) {
	if os.Getenv("PLUX_BENCH_USSD") == "" {
		t.Skip("a benchmark: run make bench-ussd")
	}
	press := worker(t)
	times := make([]time.Duration, 2000)
	for i := range times {
		started := time.Now()
		press(t.Context())
		times[i] = time.Since(started) / workSteps
	}
	slices.Sort(times)
	p95 := percentile(times, 95)
	out, err := json.Marshal(map[string]any{
		"presses": len(times), "stepsPerPress": strconv.Itoa(workSteps),
		"p50Ns": percentile(times, 50).Nanoseconds(), "p95Ns": p95.Nanoseconds(), "p99Ns": percentile(times, 99).Nanoseconds(),
	})
	if err != nil {
		t.Fatal(err)
	}
	t.Log(string(out))
	if p95 > wantStep {
		t.Errorf("p95 is %v a step, NFR-053 allows %v", p95, wantStep)
	}
}
