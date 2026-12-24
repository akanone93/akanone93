// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package brief

import (
	"maps"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// leading and trailing order the fields of an object the way a person would
// write them: what it is first, what is inside it last.
var (
	leading  = []string{"kind", "id", "key", "name", "type", "component"}
	trailing = []string{"props", "events", "slots", "children", "root"}
)

// ordered returns the fields of an object in reading order.
func ordered(obj map[string]any) []string {
	rank := func(key string) int {
		if i := slices.Index(leading, key); i >= 0 {
			return i - len(leading)
		}
		return slices.Index(trailing, key) + 1 // 0 for the others
	}
	return slices.SortedFunc(maps.Keys(obj), func(a, b string) int {
		if d := rank(a) - rank(b); d != 0 {
			return d
		}
		return strings.Compare(a, b)
	})
}

// writeValue writes JSON with the fields in reading order and a line for
// each object of a list, indented by its depth.
func writeValue(out *strings.Builder, v any, depth int) {
	switch t := v.(type) {
	case map[string]any:
		out.WriteByte('{')
		for i, key := range ordered(t) {
			if i > 0 {
				out.WriteByte(',')
			}
			out.WriteString(compact(key))
			out.WriteByte(':')
			writeValue(out, t[key], depth)
		}
		out.WriteByte('}')
	case []any:
		if !slices.ContainsFunc(t, func(v any) bool { _, ok := v.(map[string]any); return ok }) {
			out.WriteString(compact(t))
			return
		}
		out.WriteByte('[')
		for i, item := range t {
			if i > 0 {
				out.WriteByte(',')
			}
			out.WriteByte('\n')
			out.WriteString(strings.Repeat(" ", depth+1))
			writeValue(out, item, depth+1)
		}
		out.WriteByte(']')
	default:
		out.WriteString(compact(v))
	}
}

// guardText refuses a text of the project that looks like a credential
// (AI-040). The error says where it stands, not what it is.
func guardText(where, text string) error {
	if compiler.HoldsSecret(text) {
		return plxerr.New(plxerr.AISecretInText, "a text in the project's %s looks like a credential, so nothing was sent to the model", where)
	}
	return nil
}

// guardValue refuses a document in which a text looks like a credential.
func guardValue(file string, v any) error { return guardAt(file, "", v) }

// guardAt checks a value and what is inside it.
func guardAt(file, at string, v any) error {
	switch t := v.(type) {
	case string:
		if compiler.HoldsSecret(t) {
			return plxerr.New(plxerr.AISecretInText, "%s holds a text at %s that looks like a credential, so nothing was sent to the model", file, at)
		}
	case []any:
		for i, item := range t {
			if err := guardAt(file, at+plxerr.Pointer(strconv.Itoa(i)), item); err != nil {
				return err
			}
		}
	case map[string]any:
		for _, key := range slices.Sorted(maps.Keys(t)) {
			if compiler.HoldsSecret(key) {
				return plxerr.New(plxerr.AISecretInText, "%s holds a name at %s that looks like a credential, so nothing was sent to the model", file, at)
			}
			if err := guardAt(file, at+plxerr.Pointer(key), t[key]); err != nil {
				return err
			}
		}
	}
	return nil
}
