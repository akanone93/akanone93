// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"regexp"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema"
)

// hidden are the fields of the app document that a model does not see: it
// must not change them and has no use for them (AI-040, AI-042). The values
// of the environments' variables stand there.
var hidden = []string{"securityProfile", "security", "environments", "telemetry", "push", "nativeCatalogue"}

// values are the fields that hold example or starting values of an entry.
var values = []string{"default", "initial", "mock"}

// withheld lists the fields of an object that a model does not see: what
// only a person sets, extensions, whose content nobody can vouch for, and
// the values of sensitive data (AI-040).
func (p *Project) withheld(n *shape, obj map[string]any) []string {
	if len(n.Properties) == 0 {
		return nil // free-form data, not an entity of the schema
	}
	var out []string
	for _, field := range sortedKeys(obj) {
		switch {
		case strings.HasPrefix(field, "x-"),
			slices.Contains(personal, field) && n.Properties[field] != nil,
			n.def == string(schema.KindApp) && slices.Contains(hidden, field),
			slices.Contains(values, field) && p.sensitive(obj):
			out = append(out, field)
		}
	}
	return out
}

// sensitive reports whether an entry's value is sensitive: it is marked, or
// its type holds a field that is.
func (p *Project) sensitive(entry map[string]any) bool {
	typ, _ := entry["type"].(string)
	return entry["sensitive"] == true || p.mentionsGuarded(typ)
}

// typeName matches the names in a type expression such as `list<Account>`.
var typeName = regexp.MustCompile(`[A-Za-z][A-Za-z0-9]*`)

// mentionsGuarded reports whether a type expression names a type with a
// sensitive field.
func (p *Project) mentionsGuarded(typ string) bool {
	return slices.ContainsFunc(typeName.FindAllString(typ, -1), func(name string) bool { return p.guarded[name] })
}

// guardedTypes finds the declared types that hold a sensitive field, also
// through another type.
func (p *Project) guardedTypes() map[string]bool {
	p.guarded = map[string]bool{}
	for grew := true; grew; {
		grew = false
		for _, d := range p.docs {
			types, _ := d.Tree["types"].([]any)
			for _, t := range types {
				decl, _ := t.(map[string]any)
				name, _ := decl["name"].(string)
				if name == "" || p.guarded[name] {
					continue
				}
				fields, _ := decl["fields"].([]any)
				if slices.ContainsFunc(fields, func(v any) bool { f, _ := v.(map[string]any); return p.sensitive(f) }) {
					p.guarded[name], grew = true, true
				}
			}
		}
	}
	return p.guarded
}

// restore puts back what was withheld from the model, in place, where a
// value says an entity again. old is what stood in the value's place.
func (p *Project) restore(n *shape, value, old any) {
	n = p.schemas.choose(n, value)
	if n == nil {
		return
	}
	switch v := value.(type) {
	case map[string]any:
		before := p.former(n, v, old)
		for _, field := range p.withheld(n, before) {
			if _, said := v[field]; !said {
				v[field] = clone(before[field])
			}
		}
		for _, key := range sortedKeys(v) {
			if prop := n.field(key); prop != nil && !p.schemas.isID(prop) {
				p.restore(prop, v[key], before[key])
			}
		}
	case []any:
		before, _ := old.([]any)
		for _, item := range v {
			p.restore(n.Items, item, counterpart(before, item))
		}
	}
}

// former returns the entity an object says again: the existing one with its
// identifier, else what stood in its place.
func (p *Project) former(n *shape, obj map[string]any, old any) map[string]any {
	before, _ := old.(map[string]any)
	id, _ := obj["id"].(string)
	if !n.owns() || id == "" || before["id"] == any(id) {
		return before
	}
	if f := p.entity(id); f != nil {
		return f.obj
	}
	return nil
}

// counterpart finds the entry of a list with the identifier or the name of
// an item.
func counterpart(list []any, item any) any {
	obj, _ := item.(map[string]any)
	for _, field := range []string{"id", "name"} {
		if want, _ := obj[field].(string); want != "" {
			if i := entryIndex(list, field, want); i >= 0 {
				return list[i]
			}
		}
	}
	return nil
}
