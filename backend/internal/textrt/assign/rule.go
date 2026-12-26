// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package assign

import (
	"cmp"
	"math"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"unicode/utf16"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
)

// Matches evaluates a targeting rule (REL-051) on what is known: by
// attribute a string, a float64 or a bool. A condition on something that is
// not known is false, also a negative one, and a rule with a part that cannot
// be read never matches.
func Matches(r controldoc.Rule, facts map[string]any) bool {
	return readable(r, 0) && matches(r, facts)
}

// readable reports whether a runtime can evaluate a rule.
func readable(r controldoc.Rule, depth int) bool {
	if depth > controldoc.MaxRuleDepth {
		return false
	}
	if r.Attribute == "" {
		members := r.All
		if len(members) == 0 {
			members = r.Any
		}
		return len(members) > 0 && !slices.ContainsFunc(members, func(x controldoc.Rule) bool { return !readable(x, depth+1) })
	}
	single := r.Operator != controldoc.OpIn && r.Operator != controldoc.OpNotIn
	if len(r.Values) == 0 || (single && len(r.Values) > 1) || !known(r.Operator) {
		return false
	}
	return !slices.ContainsFunc(r.Values, func(text string) bool { _, ok := operand(r.ValueType, text); return !ok })
}

func matches(r controldoc.Rule, facts map[string]any) bool {
	is := func(x controldoc.Rule) bool { return matches(x, facts) }
	if r.Attribute == "" {
		if len(r.All) > 0 {
			return !slices.ContainsFunc(r.All, func(x controldoc.Rule) bool { return !is(x) })
		}
		return slices.ContainsFunc(r.Any, is)
	}
	fact := facts[r.Attribute]
	if fact == nil {
		return false
	}
	equal := func(text string) bool {
		v, _ := operand(r.ValueType, text)
		c, ok := compare(fact, v)
		return ok && c == 0
	}
	switch r.Operator {
	case controldoc.OpIn:
		return slices.ContainsFunc(r.Values, equal)
	case controldoc.OpNotIn:
		return !slices.ContainsFunc(r.Values, equal)
	default:
		v, _ := operand(r.ValueType, r.Values[0])
		c, ok := compare(fact, v)
		return ok && holds(r.Operator, c)
	}
}

func known(op controldoc.RuleOperator) bool {
	return op == controldoc.OpIn || op == controldoc.OpNotIn || holds(op, -1) || holds(op, 0) || holds(op, 1)
}

// holds reports whether an operator is true for an order.
func holds(op controldoc.RuleOperator, c int) bool {
	switch op {
	case controldoc.OpEq:
		return c == 0
	case controldoc.OpNeq:
		return c != 0
	case controldoc.OpLt:
		return c < 0
	case controldoc.OpLte:
		return c <= 0
	case controldoc.OpGt:
		return c > 0
	case controldoc.OpGte:
		return c >= 0
	default:
		return false
	}
}

// operand reads a value of a condition; false for one that does not have the
// type it says.
func operand(t controldoc.ValueType, text string) (any, bool) {
	switch t {
	case controldoc.ValueString:
		return text, true
	case controldoc.ValueNumber:
		f, err := strconv.ParseFloat(text, 64)
		return f, err == nil && !math.IsNaN(f) && !math.IsInf(f, 0)
	case controldoc.ValueBool:
		return text == "true", text == "true" || text == "false"
	default:
		return nil, false
	}
}

var (
	dottedVersion = regexp.MustCompile(`^[0-9]+(\.[0-9]+)*$`)
	decimalText   = regexp.MustCompile(`^-?[0-9]+(\.[0-9]+)?$`)
)

// compare orders two values: as versions when both are written so (1.10
// comes after 1.9), else as numbers, else as texts by their UTF-16 units, as
// Dart does. Values without an order fail every test.
func compare(a, b any) (int, bool) {
	x, aText := a.(string)
	y, bText := b.(string)
	if aText && bText && dottedVersion.MatchString(x) && dottedVersion.MatchString(y) {
		return compareVersions(x, y), true
	}
	f, aNumber := numeric(a)
	g, bNumber := numeric(b)
	switch {
	case aNumber && bNumber:
		return cmp.Compare(f, g), true
	case aText && bText:
		return slices.Compare(utf16.Encode([]rune(x)), utf16.Encode([]rune(y))), true
	default:
		return 0, a == b
	}
}

func numeric(v any) (float64, bool) {
	switch x := v.(type) {
	case float64:
		return x, true
	case string:
		if decimalText.MatchString(x) {
			f, err := strconv.ParseFloat(x, 64)
			return f, err == nil
		}
	}
	return 0, false
}

func compareVersions(a, b string) int {
	x, y := strings.Split(a, "."), strings.Split(b, ".")
	for i := range max(len(x), len(y)) {
		if c := cmp.Compare(versionPart(x, i), versionPart(y, i)); c != 0 {
			return c
		}
	}
	return 0
}

// versionPart is a number of a version; one too large counts as the largest.
func versionPart(parts []string, i int) int64 {
	if i >= len(parts) {
		return 0
	}
	n, err := strconv.ParseInt(parts[i], 10, 64)
	if err != nil {
		return math.MaxInt64
	}
	return n
}
