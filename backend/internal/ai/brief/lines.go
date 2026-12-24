// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package brief

import (
	"fmt"
	"maps"
	"path"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// pluginLine describes a plugin and what it may do.
func (b *Brief) pluginLine(d *ops.Document) string {
	line := fmt.Sprintf("%s %s %q", b.alias(d.Tree), str(d.Tree, "key"), clip(str(d.Tree, "name")))
	capabilities, _ := d.Tree["capabilities"].(map[string]any)
	for _, name := range slices.Sorted(maps.Keys(capabilities)) {
		if list, ok := capabilities[name].([]any); ok && len(list) > 0 {
			granted := make([]string, len(list))
			for i, v := range list {
				granted[i] = capability(v)
			}
			line += "; " + name + ": " + clip(strings.Join(granted, ", "))
		}
	}
	return line + note(d.Tree)
}

// capability names one thing a plugin may use: a host, a device API, or a
// function with the name the plugin calls it by.
func capability(v any) string {
	switch t := v.(type) {
	case string:
		return t
	case map[string]any:
		if alias := str(t, "alias"); alias != "" {
			return str(t, "function") + " as " + alias
		}
		if f := str(t, "function"); f != "" {
			return f
		}
	}
	return compact(v)
}

// pageLine describes how a page is opened.
func (b *Brief) pageLine(d *ops.Document) string {
	route := str(d.Tree, "route")
	if route == "" {
		route = str(d.Tree, "key")
	}
	kind := str(d.Tree, "pageKind")
	if kind == "" {
		kind = "screen"
	}
	if manifest := b.in.Project.Document(path.Join("plugins", d.Place.Plugin, "plugin.json")); manifest != nil && str(manifest.Tree, "entryPage") == d.ID() {
		kind = "entry page, " + kind
	}
	if root := blank(d.Tree); root != nil {
		kind = "still empty with the root " + b.alias(root) + ", " + kind
	}
	return fmt.Sprintf("%s %s: route %s%s%s, %s %q%s", b.alias(d.Tree), name(d), route, params(d.Tree, "params"), result(d.Tree, "result"),
		kind, clip(b.caption(d.Tree["title"])), note(d.Tree))
}

// blank returns the root of a page that shows nothing yet, as the first page
// of a new plugin does, and nil for any other page.
func blank(page map[string]any) map[string]any {
	root, _ := page["root"].(map[string]any)
	for _, content := range []string{"component", "slots", "children", "props"} {
		if root[content] != nil {
			return nil
		}
	}
	return root
}

// componentLine describes how a component is used.
func (b *Brief) componentLine(d *ops.Document) string {
	line := b.alias(d.Tree) + " " + name(d) + params(d.Tree, "props")
	if slots := objects(d.Tree, "slots"); len(slots) > 0 {
		names := make([]string, len(slots))
		for i, s := range slots {
			names[i] = str(s, "name")
		}
		line += "; slots: " + strings.Join(names, ", ")
	}
	return line + events(d.Tree) + note(d.Tree)
}

// graphLine describes an action graph as a function.
func (b *Brief) graphLine(d *ops.Document) string {
	signature := params(d.Tree, "inputs") + result(d.Tree, "output") + note(d.Tree)
	if d.Place.Plugin != b.in.Focus.Plugin {
		return name(d) + signature
	}
	line := b.alias(d.Tree) + " " + str(d.Tree, "key")
	if page := str(d.Tree, "page"); page != "" {
		line += " (only on " + b.in.Aliases.Alias("p", page) + ")"
	}
	return line + signature
}

// stateLine describes a state entry by the path it is read with.
func (*Brief) stateLine(scope string, s map[string]any) string {
	line := scope + "." + str(s, "name") + ": " + str(s, "type")
	if v := str(s, "computed"); v != "" {
		line += " = " + clip(v)
	}
	if v := str(s, "persistence"); v != "" {
		line += ", kept: " + v
	}
	return line + mark(s) + note(s)
}

// typeLine writes a type the way TypeScript would.
func (*Brief) typeLine(_ string, t map[string]any) string {
	if members, ok := t["enum"].([]any); ok {
		names := make([]string, len(members))
		for i, m := range members {
			names[i] = compact(m)
		}
		return str(t, "name") + " = " + strings.Join(names, " | ") + note(t)
	}
	fields := objects(t, "fields")
	parts := make([]string, len(fields))
	for i, f := range fields {
		parts[i] = str(f, "name") + ": " + str(f, "type") + mark(f)
	}
	return str(t, "name") + " = { " + strings.Join(parts, "; ") + " }" + note(t)
}

// dataLine describes a data source with its operations.
func (*Brief) dataLine(_ string, s map[string]any) string {
	line := "data." + str(s, "name") + ": " + str(s, "type") + ", " + str(s, "kind")
	config, _ := s["config"].(map[string]any)
	operations, _ := config["operations"].(map[string]any)
	for _, key := range slices.Sorted(maps.Keys(operations)) {
		op, _ := operations[key].(map[string]any)
		line += fmt.Sprintf("; operation %s.%s(%s)%s", str(s, "name"), key, str(op, "input"), result(op, "output"))
	}
	return line + note(s)
}

// collectionLine describes a collection of the local database.
func (*Brief) collectionLine(_ string, c map[string]any) string {
	key, _ := c["primaryKey"].([]any)
	return str(c, "key") + params(c, "fields") + ", primary key " + compact(key) + note(c)
}

// fieldLine describes a named, typed value below a root. Its value, such as
// a variable's per environment, is not told.
func (*Brief) fieldLine(root string) func(string, map[string]any) string {
	return func(_ string, f map[string]any) string {
		return root + str(f, "name") + ": " + str(f, "type") + mark(f) + note(f)
	}
}

// eventLine describes a host event.
func (*Brief) eventLine(_ string, e map[string]any) string {
	return str(e, "name") + params(e, "fields") + note(e)
}

// textLine describes a translation key with its text in the default locale.
func (b *Brief) textLine(_ string, k map[string]any) string {
	line := fmt.Sprintf("%s %s %q", b.in.Aliases.Alias("t", str(k, "id")), str(k, "key"), clip(b.messages[str(k, "id")]))
	if len(objects(k, "args")) > 0 {
		line += " with args " + params(k, "args")
	}
	return line
}

// assetLine describes an asset.
func (b *Brief) assetLine(_ string, a map[string]any) string {
	return b.in.Aliases.Alias("a", str(a, "id")) + " " + str(a, "key") + " " + str(a, "mediaType") + note(a)
}

// functionLine describes a function.
func functionLine(f map[string]any) string {
	return str(f, "name") + result(f, "outputType") + ", runs on the " + str(f, "placement") + note(f)
}

// tokens flattens the design tokens. A group's type is inherited (THM-001).
func tokens(v any, at, typ string) []entry {
	group, ok := v.(map[string]any)
	if !ok {
		return nil
	}
	if t := str(group, "$type"); t != "" {
		typ = t
	}
	if value, ok := group["$value"]; ok {
		line := at + " " + typ + " " + clip(compact(value))
		extensions, _ := group["$extensions"].(map[string]any)
		if dark, ok := extensions["dev.plux.dark"]; ok {
			line += ", dark " + clip(compact(dark))
		}
		if d := str(group, "$description"); d != "" {
			line += " — " + clip(d)
		}
		return []entry{{search: at, line: func() string { return line }}}
	}
	var out []entry
	for _, key := range slices.Sorted(maps.Keys(group)) {
		if strings.HasPrefix(key, "$") {
			continue
		}
		child := key
		if at != "" {
			child = at + "." + key
		}
		out = append(out, tokens(group[key], child, typ)...)
	}
	return out
}

// name returns the name a document is asked for with.
func name(d *ops.Document) string {
	if d.Place.Plugin == "" {
		return str(d.Tree, "key")
	}
	return d.Place.Plugin + "/" + str(d.Tree, "key")
}

// caption returns the text of a value: a literal, a translation in the
// default locale, or the binding.
func (b *Brief) caption(v any) string {
	switch t := v.(type) {
	case nil:
		return ""
	case string:
		return t
	case map[string]any:
		if id := str(t, "$t"); id != "" {
			return b.messages[id]
		}
		if e := str(t, "$expr"); e != "" {
			return e
		}
	}
	return compact(v)
}

// params writes a list of parameters like a function's. A parameter without
// `required` or a default may be left out.
func params(obj map[string]any, list string) string {
	items := objects(obj, list)
	parts := make([]string, len(items))
	for i, p := range items {
		optional := ""
		if v, says := p["required"]; says && v != true {
			optional = "?"
		}
		parts[i] = str(p, "name") + optional + ": " + str(p, "type") + mark(p)
	}
	return "(" + strings.Join(parts, ", ") + ")"
}

// result writes a result type; nothing when there is none.
func result(obj map[string]any, field string) string {
	if t := str(obj, field); t != "" {
		return " → " + t
	}
	return ""
}

// events lists the events of a component or a native widget.
func events(obj map[string]any) string {
	list := objects(obj, "events")
	if len(list) == 0 {
		return ""
	}
	parts := make([]string, len(list))
	for i, e := range list {
		parts[i] = str(e, "name")
		if payload := str(e, "payload"); payload != "" {
			parts[i] += "(" + payload + ")"
		}
	}
	return "; events: " + strings.Join(parts, ", ")
}

// mark says that a value is sensitive.
func mark(obj map[string]any) string {
	if obj["sensitive"] == true {
		return " [sensitive]"
	}
	return ""
}

// note returns the description as the end of a line.
func note(obj map[string]any) string {
	if d := str(obj, "description"); d != "" {
		return " — " + clip(d)
	}
	return ""
}

// clipLength bounds a free text in a line, in characters.
const clipLength = 160

// clip brings a free text of the project into one line.
func clip(s string) string {
	s = strings.Join(strings.Fields(s), " ")
	if r := []rune(s); len(r) > clipLength {
		return string(r[:clipLength]) + "…"
	}
	return s
}

// compact writes a value as JSON in one line.
func compact(v any) string {
	data, err := jcs.Marshal(v)
	if err != nil {
		return "?" // a parsed document always marshals
	}
	return string(data)
}

// str returns a text field of an object.
func str(obj map[string]any, field string) string {
	s, _ := obj[field].(string)
	return s
}

// objects returns the objects of a list field.
func objects(obj map[string]any, field string) []map[string]any {
	list, _ := obj[field].([]any)
	out := make([]map[string]any, 0, len(list))
	for _, v := range list {
		if item, ok := v.(map[string]any); ok {
			out = append(out, item)
		}
	}
	return out
}
