// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"cmp"
	"encoding/json"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// recordFilter is the filter of a database source (DB-006): one comparison,
// or several joined by and, or and not.
type recordFilter struct {
	// join is `and`, `or` or `not`, or empty for a comparison.
	join  string
	parts []*recordFilter
	// bad says that the filter could not be read.
	bad       bool
	field, op string
	value     any
	param     string
}

const (
	filterAnd = "and"
	filterOr  = "or"
	filterNot = "not"
)

// The operators of a comparison.
const (
	opEqual      = "eq"
	opNotEqual   = "ne"
	opLess       = "lt"
	opAtMost     = "le"
	opGreater    = "gt"
	opAtLeast    = "ge"
	opIn         = "in"
	opContains   = "contains"
	opStartsWith = "startsWith"
	opIsNull     = "isNull"
	opNotNull    = "notNull"
)

func readFilter(v pxl.Value) *recordFilter {
	m, ok := v.(pxl.Map)
	if !ok {
		return &recordFilter{bad: true}
	}
	for _, join := range []string{filterAnd, filterOr} {
		if list, ok := m[join].(pxl.List); ok {
			f := &recordFilter{join: join}
			for _, x := range list {
				f.parts = append(f.parts, readFilter(x))
			}
			return f
		}
	}
	if x, ok := m[filterNot]; ok {
		return &recordFilter{join: filterNot, parts: []*recordFilter{readFilter(x)}}
	}
	c := config(m)
	return &recordFilter{field: c.text("field"), op: c.text("op"), value: jsonOf(m["value"]), param: c.text("param")}
}

// bind replaces the parameters a filter names by their values.
func (f *recordFilter) bind(params pxl.Map) (*recordFilter, error) {
	if f == nil {
		return nil, nil //nolint:nilnil // No filter stays no filter.
	}
	out := *f
	out.parts = make([]*recordFilter, len(f.parts))
	for i, p := range f.parts {
		bound, err := p.bind(params)
		if err != nil {
			return nil, err
		}
		out.parts[i] = bound
	}
	if f.param != "" {
		v, ok := params[f.param]
		if !ok {
			return nil, errQuery("the filter names param %s, which the source does not give", f.param)
		}
		out.param, out.value = "", jsonOf(v)
	}
	return &out, nil
}

// fieldKind is how a field compares.
type fieldKind uint8

const (
	fieldText fieldKind = iota
	fieldInteger
	fieldReal
	fieldBool
	fieldJSON
)

func fieldKindOf(t *pxl.Type) fieldKind {
	if t == nil {
		return fieldJSON
	}
	switch t.Kind() {
	case pxl.KindString, pxl.KindDate, pxl.KindDateTime, pxl.KindColor, pxl.KindAsset, pxl.KindRoute, pxl.KindDecimal:
		return fieldText
	case pxl.KindInt, pxl.KindDuration:
		return fieldInteger
	case pxl.KindDouble:
		return fieldReal
	case pxl.KindBool:
		return fieldBool
	default:
		return fieldJSON
	}
}

func (k fieldKind) accepts(v any) bool {
	switch k {
	case fieldText:
		_, ok := v.(string)
		return ok
	case fieldInteger:
		n, ok := v.(json.Number)
		return ok && !strings.ContainsAny(n.String(), ".eE")
	case fieldReal:
		_, ok := v.(json.Number)
		return ok
	case fieldBool:
		_, ok := v.(bool)
		return ok
	default:
		return true
	}
}

// check compares a filter with the fields of a collection.
func (f *recordFilter) check(c *collectionModel) error {
	if f == nil {
		return nil
	}
	if f.bad {
		return errQuery("a filter of %s is malformed", c.key)
	}
	for _, p := range f.parts {
		if err := p.check(c); err != nil {
			return err
		}
	}
	if f.join != "" {
		return nil
	}
	field := c.field(f.field)
	if field == nil {
		return errQuery("%s is not a field of %s", f.field, c.key)
	}
	kind := fieldKindOf(field.typ)
	values := []any{f.value}
	switch f.op {
	case opIsNull, opNotNull:
		return nil
	case opEqual, opNotEqual:
		if f.value == nil {
			return nil
		}
	case opIn:
		list, ok := f.value.([]any)
		if !ok {
			return errQuery("in takes a list")
		}
		values = list
	case opLess, opAtMost, opGreater, opAtLeast:
		if kind == fieldJSON {
			return errQuery("%s does not apply to %s (%s)", f.op, f.field, field.typ)
		}
	case opContains, opStartsWith:
		if kind != fieldText {
			return errQuery("%s does not apply to %s (%s)", f.op, f.field, field.typ)
		}
	default:
		return errQuery("a filter of %s has no known operator", c.key)
	}
	if !slices.ContainsFunc(values, func(v any) bool { return !kind.accepts(v) }) {
		return nil
	}
	return errQuery("the value compared with %s is not a %s", f.field, field.typ)
}

// matches says whether a record passes. The filter has been checked.
func (f *recordFilter) matches(row map[string]any) bool {
	if f == nil {
		return true
	}
	passes := func(p *recordFilter) bool { return p.matches(row) }
	switch f.join {
	case filterAnd:
		return !slices.ContainsFunc(f.parts, func(p *recordFilter) bool { return !passes(p) })
	case filterOr:
		return slices.ContainsFunc(f.parts, passes)
	case filterNot:
		return !passes(f.parts[0])
	}
	v := row[f.field]
	switch f.op {
	case opIsNull:
		return v == nil
	case opNotNull:
		return v != nil
	case opEqual:
		return equalJSON(v, f.value)
	case opNotEqual:
		return !equalJSON(v, f.value)
	case opIn:
		list, _ := f.value.([]any)
		return slices.ContainsFunc(list, func(x any) bool { return equalJSON(v, x) })
	case opContains, opStartsWith:
		text, isText := v.(string)
		part, _ := f.value.(string)
		return isText && (f.op == opStartsWith && strings.HasPrefix(text, part) || f.op == opContains && strings.Contains(text, part))
	default:
		return v != nil && f.inOrder(compareJSON(v, f.value))
	}
}

func (f *recordFilter) inOrder(c int) bool {
	switch f.op {
	case opLess:
		return c < 0
	case opAtMost:
		return c <= 0
	case opGreater:
		return c > 0
	default:
		return c >= 0
	}
}

// compareJSON orders two JSON values: null first, numbers by their value,
// texts by their characters, false before true.
func compareJSON(a, b any) int {
	if a == nil || b == nil {
		return cmp.Compare(rankOfNull(a), rankOfNull(b))
	}
	switch x := a.(type) {
	case json.Number:
		if y, ok := b.(json.Number); ok {
			return compareNumbers(x, y)
		}
	case string:
		if y, ok := b.(string); ok {
			return strings.Compare(x, y)
		}
	case bool:
		if y, ok := b.(bool); ok {
			return cmp.Compare(rankOfTrue(x), rankOfTrue(y))
		}
	}
	return bytes.Compare(plainJSON(a), plainJSON(b))
}

func rankOfNull(v any) int {
	if v == nil {
		return 0
	}
	return 1
}

func rankOfTrue(v bool) int {
	if v {
		return 1
	}
	return 0
}

func compareNumbers(a, b json.Number) int {
	x, xerr := a.Int64()
	y, yerr := b.Int64()
	if xerr == nil && yerr == nil {
		return cmp.Compare(x, y)
	}
	// Neither fails: both were read as JSON numbers.
	f, _ := a.Float64()
	g, _ := b.Float64()
	return cmp.Compare(f, g)
}

func plainJSON(v any) []byte {
	data, err := json.Marshal(v)
	if err != nil {
		return nil // A value read from JSON has a JSON form.
	}
	return data
}

func equalJSON(a, b any) bool {
	if a == nil || b == nil {
		return a == nil && b == nil
	}
	return compareJSON(a, b) == 0
}
