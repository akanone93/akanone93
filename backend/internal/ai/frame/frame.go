// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package frame

import (
	"fmt"
	"regexp"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// Frame holds the texts that are the same in every conversation. It is
// immutable and safe for concurrent use.
type Frame struct {
	structure string
	index     string
	functions string
}

// New renders the texts from the registries and schemas of this build.
func New() (*Frame, error) {
	structure, err := renderStructure()
	if err != nil {
		return nil, fmt.Errorf("frame.New: %w", err)
	}
	functions, err := renderFunctions()
	if err != nil {
		return nil, fmt.Errorf("frame.New: %w", err)
	}
	return &Frame{structure: structure, index: renderIndex(), functions: functions}, nil
}

// Structure describes the documents as TypeScript types.
func (f *Frame) Structure() string { return f.structure }

// Index lists every widget by category, then every action, one line each.
func (f *Frame) Index() string { return f.index }

// Functions lists the functions of PXL with their signatures.
func (f *Frame) Functions() string { return f.functions }

// renderIndex writes the index. Layout helpers and content are grouped by
// the descriptor's category, so that a model finds alternatives together.
func renderIndex() string {
	var b strings.Builder
	groups := map[string][]registry.Widget{}
	for _, w := range registry.Widgets() {
		if w.Deprecated == nil && !slices.Contains(parked, w.Phase) {
			groups[w.Category] = append(groups[w.Category], w)
		}
	}
	b.WriteString("WIDGETS\n")
	for _, category := range sortedKeys(groups) {
		fmt.Fprintf(&b, "[%s]\n", category)
		for _, w := range groups[category] {
			fmt.Fprintf(&b, "%s: %s\n", w.Type, oneLine(w.Description))
		}
	}
	actions := map[string][]registry.Action{}
	for _, a := range registry.Actions() {
		if !slices.Contains(parked, a.Phase) {
			actions[a.Category] = append(actions[a.Category], a)
		}
	}
	b.WriteString("ACTIONS\n")
	for _, category := range sortedKeys(actions) {
		fmt.Fprintf(&b, "[%s]\n", category)
		for _, a := range actions[category] {
			fmt.Fprintf(&b, "%s: %s\n", a.Name, oneLine(a.Description))
		}
	}
	return b.String()
}

// renderFunctions lists the PXL functions as the language service proposes
// them, so the list is the one the checker knows.
func renderFunctions() (string, error) {
	env, err := pxl.NewEnv(pxl.EnvSpec{})
	if err != nil {
		return "", fmt.Errorf("the empty PXL environment: %w", err)
	}
	service := pxl.NewService(env, pxl.DefaultOptions())
	var b strings.Builder
	listed := map[string]bool{}
	// The second source proposes the members of a list, among them the
	// macros, which exist only behind a dot.
	for _, src := range []string{"", "[1]."} {
		for _, item := range service.Complete(src, len(src)).Items {
			if strings.Contains(item.Detail, "(") && !listed[item.Label] {
				listed[item.Label] = true
				b.WriteString(item.Detail + "\n")
			}
		}
	}
	return b.String(), nil
}

// parked are the phases that are not part of the product (spec §5.5): what
// they bring is never offered.
var parked = []string{"P13", "P14", "P15"}

// citation matches references to the specification, which mean nothing to a
// model.
var citation = regexp.MustCompile(`\s*\((?:[A-Z][A-Z0-9]{1,4}-\d{3}|§|ADR-|Appendix )[^)]*\)`)

// oneLine drops citations, collapses white space and drops the final full
// stop.
func oneLine(s string) string {
	s = citation.ReplaceAllString(s, "")
	return strings.TrimSuffix(strings.Join(strings.Fields(s), " "), ".")
}

// sortedKeys returns the keys of m in order.
func sortedKeys[V any](m map[string]V) []string {
	keys := make([]string, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	slices.Sort(keys)
	return keys
}
