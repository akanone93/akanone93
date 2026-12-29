// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package frame

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io/fs"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema"
)

// roots are the documents a model may write, in the order they are
// described.
var roots = []struct{ file, name string }{
	{"page.schema.json", "Page"},
	{"action-graph.schema.json", "ActionGraph"},
	{"component.schema.json", "Component"},
}

// withheld are the fields a model is not told about, because it must not
// write them: the server fills the first three; waiving an accessibility
// finding is a person's decision with a permission of its own (A11Y-008);
// experiments are set up by a person, and their variants are edited there
// (ABT-001).
var withheld = []string{"$schema", "schemaVersion", "version", "a11yWaivers", "experiment", "control", "variants"}

// idType is the name of the identifier type; a new entity may leave its
// identifier out, and the server mints one (ADR-0017).
const idType = "Id"

// referenceDef is the one definition whose field `id` names an entity that
// exists instead of the entity itself, so it is never left out.
const referenceDef = "componentRef"

// notes replace the description of definitions that mean something else to
// a model than to a person: it sees aliases, never identifiers, and is not
// offered experiments (ADR-0017, D-15).
var notes = map[string]string{
	"id":           "The alias of an entity: n12 for one that exists, @name for one you create",
	"node":         "A node of a tree: a widget with `type`, or an instance of a component with `component`",
	"typeExpr":     "A type: string, bool, int, double, decimal, money, date, dateTime, duration, color, a declared type, with `?` when it can be null, or list<T>, map<string,T>",
	"componentRef": "The component, by its alias",
}

// jsonSchema is the part of JSON Schema the document schemas use.
type jsonSchema struct {
	Ref                  string          `json:"$ref"`
	Type                 json.RawMessage `json:"type"`
	Const                any             `json:"const"`
	Enum                 []any           `json:"enum"`
	Properties           json.RawMessage `json:"properties"`
	Required             []string        `json:"required"`
	Items                *jsonSchema     `json:"items"`
	AdditionalProperties json.RawMessage `json:"additionalProperties"`
	OneOf                []*jsonSchema   `json:"oneOf"`
	AnyOf                []*jsonSchema   `json:"anyOf"`
	Description          string          `json:"description"`
	Minimum              *float64        `json:"minimum"`
	Maximum              *float64        `json:"maximum"`
}

// structure renders types and remembers which ones are still to be written.
type structure struct {
	defs  map[string]*jsonSchema
	queue []string
	seen  map[string]bool
}

// renderStructure writes the document types a model may use, starting from
// the roots and following every reference.
func renderStructure() (string, error) {
	files := schema.JSONSchemas()
	var common struct {
		Defs map[string]*jsonSchema `json:"$defs"`
	}
	if err := readJSON(files, "common.schema.json", &common); err != nil {
		return "", err
	}
	s := &structure{defs: common.Defs, seen: map[string]bool{}}
	var b strings.Builder
	for _, root := range roots {
		var doc jsonSchema
		if err := readJSON(files, root.file, &doc); err != nil {
			return "", err
		}
		body, err := s.object(&doc, "", true)
		if err != nil {
			return "", fmt.Errorf("%s: %w", root.file, err)
		}
		fmt.Fprintf(&b, "type %s = %s\n", root.name, body)
	}
	for len(s.queue) > 0 {
		name := s.queue[0]
		s.queue = s.queue[1:]
		def := s.defs[name]
		if def == nil {
			return "", fmt.Errorf("common.schema.json defines no %q", name)
		}
		body, err := s.definition(name, def)
		if err != nil {
			return "", fmt.Errorf("%s: %w", name, err)
		}
		text, replaced := notes[name]
		if !replaced {
			text = def.Description
		}
		fmt.Fprintf(&b, "type %s = %s%s\n", pascal(name), body, comment(text))
	}
	return b.String(), nil
}

// readJSON decodes one embedded schema file.
func readJSON(files fs.FS, name string, into any) error {
	data, err := fs.ReadFile(files, name)
	if err != nil {
		return fmt.Errorf("read %s: %w", name, err)
	}
	if err := json.Unmarshal(data, into); err != nil {
		return fmt.Errorf("decode %s: %w", name, err)
	}
	return nil
}

// definition renders the body of a shared definition.
func (s *structure) definition(name string, def *jsonSchema) (string, error) {
	if name == referenceDef {
		return s.object(def, "", false)
	}
	return s.expr(def, "")
}

// expr renders a schema as a TypeScript type expression.
func (s *structure) expr(n *jsonSchema, indent string) (string, error) {
	switch {
	case n.Ref != "":
		return s.reference(n.Ref), nil
	case n.Const != nil:
		return literal(n.Const), nil
	case len(n.Enum) > 0:
		values := make([]string, len(n.Enum))
		for i, v := range n.Enum {
			values[i] = literal(v)
		}
		return strings.Join(values, " | "), nil
	case len(n.Properties) > 0:
		return s.object(n, indent, true)
	case len(n.OneOf) > 0:
		return s.union(n.OneOf, indent)
	case len(n.AnyOf) > 0:
		return s.union(n.AnyOf, indent)
	}
	return s.plain(n, indent)
}

// reference queues the referenced definition and returns its type name.
func (s *structure) reference(ref string) string {
	name := ref[strings.LastIndex(ref, "/")+1:]
	switch name {
	case "text", "description":
		return "string"
	}
	if !s.seen[name] {
		s.seen[name] = true
		s.queue = append(s.queue, name)
	}
	return pascal(name)
}

// union renders alternatives, each once.
func (s *structure) union(alternatives []*jsonSchema, indent string) (string, error) {
	var parts []string
	for _, a := range alternatives {
		part, err := s.expr(a, indent)
		if err != nil {
			return "", err
		}
		if !slices.Contains(parts, part) {
			parts = append(parts, part)
		}
	}
	return strings.Join(parts, " | "), nil
}

// plain renders a schema without properties or alternatives by its type.
func (s *structure) plain(n *jsonSchema, indent string) (string, error) {
	var types []string
	if len(n.Type) > 0 {
		var one string
		if err := json.Unmarshal(n.Type, &one); err == nil {
			types = []string{one}
		} else if err := json.Unmarshal(n.Type, &types); err != nil {
			return "", fmt.Errorf("type %s: %w", n.Type, err)
		}
	}
	if len(types) == 0 {
		return "Json", nil
	}
	out := make([]string, len(types))
	for i, t := range types {
		switch t {
		case "integer":
			out[i] = "int"
		case "array":
			item, err := s.item(n, indent)
			if err != nil {
				return "", err
			}
			out[i] = item + "[]"
		case "object":
			value, err := s.mapValue(n, indent)
			if err != nil {
				return "", err
			}
			out[i] = "{ [name: string]: " + value + " }"
		default:
			out[i] = t
		}
	}
	return strings.Join(out, " | "), nil
}

// item renders the type of the entries of a list.
func (s *structure) item(n *jsonSchema, indent string) (string, error) {
	if n.Items == nil {
		return "Json", nil
	}
	item, err := s.expr(n.Items, indent)
	if strings.Contains(item, " | ") {
		item = "(" + item + ")"
	}
	return item, err
}

// mapValue renders the values of an object with free keys.
func (s *structure) mapValue(n *jsonSchema, indent string) (string, error) {
	raw := bytes.TrimSpace(n.AdditionalProperties)
	if len(raw) == 0 || raw[0] != '{' {
		return "Json", nil
	}
	var value jsonSchema
	if err := json.Unmarshal(raw, &value); err != nil {
		return "", fmt.Errorf("additionalProperties: %w", err)
	}
	return s.expr(&value, indent)
}

// object renders an object type, one field per line, in the order the
// schema lists them. With mints, its own `id` may be left out.
func (s *structure) object(n *jsonSchema, indent string, mints bool) (string, error) {
	props := map[string]*jsonSchema{}
	if err := json.Unmarshal(n.Properties, &props); err != nil {
		return "", fmt.Errorf("properties: %w", err)
	}
	names, err := keysInOrder(n.Properties)
	if err != nil {
		return "", err
	}
	var b strings.Builder
	b.WriteString("{" + comment(exactlyOne(n)) + "\n")
	inner := indent + "  "
	for _, name := range names {
		if slices.Contains(withheld, name) {
			continue
		}
		typ, err := s.expr(props[name], inner)
		if err != nil {
			return "", fmt.Errorf("%s: %w", name, err)
		}
		optional := "?"
		minted := mints && name == "id" && typ == idType
		if slices.Contains(n.Required, name) && !minted {
			optional = ""
		}
		fmt.Fprintf(&b, "%s%s%s: %s%s\n", inner, name, optional, typ, comment(fieldNote(props[name])))
	}
	b.WriteString(indent + "}")
	return b.String(), nil
}

// exactlyOne words an object's rule that exactly one of several fields is
// set.
func exactlyOne(n *jsonSchema) string {
	var names []string
	for _, a := range n.OneOf {
		if len(a.Required) == 1 {
			names = append(names, a.Required[0])
		}
	}
	if len(names) < 2 {
		return ""
	}
	return "set exactly one of " + strings.Join(names, ", ")
}

// fieldNote is what a field's line says beside its type.
func fieldNote(n *jsonSchema) string {
	text := n.Description
	switch {
	case n.Minimum != nil && n.Maximum != nil:
		text = strings.TrimSpace(fmt.Sprintf("%s %s..%s", text, number(*n.Minimum), number(*n.Maximum)))
	case n.Minimum != nil && *n.Minimum > 0:
		text = strings.TrimSpace(fmt.Sprintf("%s min %s", text, number(*n.Minimum)))
	}
	return text
}

// comment renders a description behind a line, without citations.
func comment(text string) string {
	text = oneLine(text)
	if text == "" {
		return ""
	}
	return " // " + text
}

// keysInOrder returns the keys of a JSON object as written.
func keysInOrder(raw json.RawMessage) ([]string, error) {
	dec := json.NewDecoder(bytes.NewReader(raw))
	if _, err := dec.Token(); err != nil {
		return nil, fmt.Errorf("properties: %w", err)
	}
	var keys []string
	for dec.More() {
		key, err := dec.Token()
		if err != nil {
			return nil, fmt.Errorf("properties: %w", err)
		}
		keys = append(keys, fmt.Sprint(key))
		var skip json.RawMessage
		if err := dec.Decode(&skip); err != nil {
			return nil, fmt.Errorf("properties: %w", err)
		}
	}
	return keys, nil
}

// literal renders a constant.
func literal(v any) string {
	if s, ok := v.(string); ok {
		return strconv.Quote(s)
	}
	return fmt.Sprint(v)
}

// number renders a bound without an exponent.
func number(v float64) string { return strconv.FormatFloat(v, 'f', -1, 64) }

// pascal turns a definition's name into a type name.
func pascal(name string) string { return strings.ToUpper(name[:1]) + name[1:] }
