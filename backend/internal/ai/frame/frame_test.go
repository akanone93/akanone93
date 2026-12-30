// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package frame_test

import (
	"flag"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ai/frame"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

var update = flag.Bool("update", false, "rewrite the golden files")

// newFrame renders the frame of this build.
func newFrame(t *testing.T) *frame.Frame {
	t.Helper()
	f, err := frame.New()
	if err != nil {
		t.Fatal(err)
	}
	return f
}

// golden compares got with a committed file, so that every change of what a
// model is told is seen in review.
func golden(t *testing.T, name, got string) {
	t.Helper()
	path := filepath.Join("testdata", name)
	if *update {
		if err := os.WriteFile(path, []byte(got), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	want, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if got != string(want) {
		t.Errorf("%s changed; run go test ./internal/ai/frame -update and review the difference", name)
	}
}

// TestFrameGolden pins the texts every conversation starts with.
// Verifies: AI-004, AI-051.
func TestFrameGolden_AI_004(t *testing.T) {
	t.Parallel()
	f := newFrame(t)
	golden(t, "structure.txt", f.Structure())
	golden(t, "index.txt", f.Index())
	golden(t, "functions.txt", f.Functions())
}

// TestIndexIsComplete checks that the index has one line for every widget
// and action a page may use, and none for a parked phase.
// Verifies: AI-004.
func TestIndexIsComplete_AI_004(t *testing.T) {
	t.Parallel()
	index := "\n" + newFrame(t).Index()

	for _, w := range registry.Widgets() {
		if got := strings.Count(index, "\n"+w.Type+": "); w.Deprecated == nil && got != 1 {
			t.Errorf("widget %s has %d lines, want 1", w.Type, got)
		}
	}
	for _, a := range registry.Actions() {
		want := 1
		if a.Phase == "P13" {
			want = 0
		}
		if got := strings.Count(index, "\n"+a.Name+": "); got != want {
			t.Errorf("action %s has %d lines, want %d", a.Name, got, want)
		}
	}
}

// TestFrameFitsSmallModels keeps the fixed part of a conversation below
// half of a 32k context, at the usual four bytes per token.
func TestFrameFitsSmallModels(t *testing.T) {
	t.Parallel()
	f := newFrame(t)
	const maxBytes = 56_000
	if got := len(f.Structure()) + len(f.Index()) + len(f.Functions()); got > maxBytes {
		t.Errorf("the frame has %d bytes, want at most %d", got, maxBytes)
	}
}

// TestFrameWithholdsWhatOnlyAPersonDecides checks that the model is not told
// about fields it must not write, nor shown citations of the specification.
// Verifies: AI-042.
func TestFrameWithholdsWhatOnlyAPersonDecides_AI_042(t *testing.T) {
	t.Parallel()
	f := newFrame(t)
	for _, field := range []string{"a11yWaivers", "schemaVersion", "experiment?", "variants?", "$schema"} {
		if strings.Contains(f.Structure(), field) {
			t.Errorf("the structure names %s", field)
		}
	}
	citation := regexp.MustCompile(`\(([A-Z]{3}-\d{3}|§|ADR-)`)
	for name, text := range map[string]string{"structure": f.Structure(), "index": f.Index()} {
		if found := citation.FindString(text); found != "" {
			t.Errorf("the %s cites the specification: %s", name, found)
		}
	}
}

// TestDetails checks that an item's details bring the types it uses, once.
// Verifies: AI-004.
func TestDetails_AI_004(t *testing.T) {
	t.Parallel()
	known := map[string]bool{}

	text, unknown := frame.Details([]string{"ListTile", "navigate", "NoSuchWidget", "startPayment"}, known)

	for _, want := range []string{"widget ListTile: ", "action navigate: ", "type TextStyle: ", "enum FontWeight: "} {
		if strings.Count(text, want) != 1 {
			t.Errorf("details hold %q %d times, want once", want, strings.Count(text, want))
		}
	}
	if got := strings.Join(unknown, " "); got != "NoSuchWidget startPayment" {
		t.Errorf("unknown = %q", got)
	}
	again, _ := frame.Details([]string{"ListTile", "Text"}, known)
	if strings.Contains(again, "widget ListTile") || strings.Contains(again, "type TextStyle") {
		t.Errorf("details repeat what the conversation has:\n%s", again)
	}
}

// TestDetailsOfEveryItem renders every item, so that no descriptor can break
// a conversation.
func TestDetailsOfEveryItem(t *testing.T) {
	t.Parallel()
	var names []string
	for _, w := range registry.Widgets() {
		names = append(names, w.Type)
	}
	for _, v := range registry.ValueTypes() {
		names = append(names, v.Name)
	}
	for _, e := range registry.Enums() {
		names = append(names, e.Name)
	}
	text, unknown := frame.Details(names, map[string]bool{})
	if len(unknown) > 0 || text == "" {
		t.Errorf("unknown = %v, %d bytes", unknown, len(text))
	}
	golden(t, "details.txt", text)
}
