// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"encoding/json"
	"fmt"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// structural are the fields of an entity that setValue does not reach, with
// what to do instead.
var structural = map[string]string{
	"id": "an identifier never changes", "kind": "a document keeps its kind", "key": "a person renames documents",
	"schemaVersion": "the server sets it", "version": "the server sets it", "pages": "the server lists the pages",
	"root": "use replaceNode on the root node", "children": "use insertNode, moveNode and deleteNode", "slots": "use insertNode, moveNode and deleteNode",
	"a11yWaivers": "a person waives a finding", "experiment": "a person sets up experiments", "control": "a person sets up experiments", "variants": "a person sets up experiments",
}

// reach finds the entity an alias names, to change it.
func (e *Editor) reach(alias string) (*found, error) {
	id, err := e.id("target", alias)
	if err != nil {
		return nil, err
	}
	f := e.project.entity(id)
	if f == nil {
		return nil, refusef("target: %q is not part of a document you can change", alias)
	}
	e.project.touched = e.project.docs[e.project.index[id]]
	return f, nil
}

// target finds the entity an alias names and splits the path inside it.
func (e *Editor) target(op Operation) (*found, []string, error) {
	f, err := e.reach(op.Target)
	if err != nil {
		return nil, nil, err
	}
	steps, err := splitPointer(op.Path)
	if err != nil {
		return nil, nil, err
	}
	if err := unprotected(f, steps[0]); err != nil {
		return nil, nil, err
	}
	if instead, ok := structural[steps[0]]; ok {
		return nil, nil, refusef("path: %q cannot be set: %s", "/"+steps[0], instead)
	}
	return f, steps, nil
}

// unprotected refuses the fields of the app that AI must not touch.
func unprotected(f *found, field string) error {
	if f.shape.def == string(schema.KindApp) && slices.Contains(protected, field) {
		return forbidden(fmt.Sprintf("the app's %q is set by a person, never by AI; leave it as it is", field))
	}
	return nil
}

// splitPointer splits a JSON Pointer that names at least one step.
func splitPointer(pointer string) ([]string, error) {
	rest, ok := strings.CutPrefix(pointer, "/")
	if !ok || rest == "" {
		return nil, refusef("path: %q must be a JSON Pointer inside the target, such as /props/title", pointer)
	}
	steps := strings.Split(rest, "/")
	for i, s := range steps {
		steps[i] = unescape(s)
	}
	return steps, nil
}

// joinPointer writes a JSON Pointer.
func joinPointer(steps ...string) string {
	return plxerr.Pointer(steps...)
}

// setValue sets one value of an entity, creating the objects on the way.
func (e *Editor) setValue(op Operation) error {
	f, steps, err := e.target(op)
	if err != nil {
		return err
	}
	if items, _ := e.project.schemas.namedList(f.shape, steps[0]); items != nil && len(steps) == 1 {
		return refusef("path: %q is a list of named entries; use upsertEntry and removeEntry", steps[0])
	}
	n := e.project.schemas.shapeAt(f.shape, f.obj, steps)
	if n == nil {
		return refusef("path: %s has no %q", defName(f.shape), op.Path)
	}
	now, _ := lookup(f.obj, steps)
	value, err := e.adopt(n, op.Value, now)
	if err != nil {
		return err
	}
	return assign(f.obj, steps, value)
}

// shapeAt follows a path from an entity to the shape of the value there; nil
// where the schema declares nothing.
func (s *Schemas) shapeAt(n *shape, value any, steps []string) *shape {
	for _, step := range steps {
		if n = s.child(n, value, step); n == nil {
			return nil
		}
		value = descend(value, step)
	}
	return n
}

// descend returns the value one step down, or nil. A missing object counts as
// empty, so that shapes are found on a path that does not exist yet.
func descend(value any, step string) any {
	switch v := value.(type) {
	case map[string]any:
		if next, ok := v[step]; ok {
			return next
		}
	case []any:
		if i, err := strconv.Atoi(step); err == nil && i >= 0 && i < len(v) {
			return v[i]
		}
	}
	return map[string]any{}
}

// assign sets the value at a path below obj.
func assign(obj map[string]any, steps []string, value any) error {
	if len(steps) == 1 {
		obj[steps[0]] = value
		return nil
	}
	switch next := obj[steps[0]].(type) {
	case map[string]any:
		return assign(next, steps[1:], value)
	case []any:
		return assignItem(next, steps, value, func(list []any) { obj[steps[0]] = list })
	default:
		if _, exists := obj[steps[0]]; exists && next != nil {
			return refusef("path: %q holds %s, which has nothing below it", steps[0], jsonType(next))
		}
		inner := map[string]any{}
		if err := assign(inner, steps[1:], value); err != nil {
			return err
		}
		obj[steps[0]] = inner
		return nil
	}
}

// assignItem sets an item of the list at steps[0], or a value below it;
// store puts the list back when it grew.
func assignItem(list []any, steps []string, value any, store func([]any)) error {
	if steps[1] == "-" && len(steps) == 2 {
		store(append(slices.Clone(list), value))
		return nil
	}
	i, err := strconv.Atoi(steps[1])
	if err != nil || i < 0 || i >= len(list) {
		return refusef("path: %q has no item %s", steps[0], steps[1])
	}
	if len(steps) == 2 {
		list[i] = value
		return nil
	}
	item, ok := list[i].(map[string]any)
	if !ok {
		return refusef("path: item %d of %q has nothing below it", i, steps[0])
	}
	return assign(item, steps[2:], value)
}

// unsetValue removes one value of an entity and the object it leaves empty.
func (e *Editor) unsetValue(op Operation) error {
	f, steps, err := e.target(op)
	if err != nil {
		return err
	}
	if !remove(f.obj, steps) {
		return refusef("path: there is nothing at %q", op.Path)
	}
	return nil
}

// remove deletes the value at a path of objects; false when there is none.
func remove(obj map[string]any, steps []string) bool {
	next, ok := obj[steps[0]]
	if !ok {
		return false
	}
	if len(steps) == 1 {
		delete(obj, steps[0])
		return true
	}
	inner, ok := next.(map[string]any)
	if !ok || !remove(inner, steps[1:]) {
		return false
	}
	if len(inner) == 0 {
		delete(obj, steps[0])
	}
	return true
}

// entries finds a named list of an entity and the field its entries are
// named by: `name`, or `id` for the steps of an action graph.
func (e *Editor) entries(op Operation) (f *found, items *shape, nameField string, err error) {
	if f, err = e.reach(op.Target); err != nil {
		return nil, nil, "", err
	}
	if err := unprotected(f, op.List); err != nil {
		return nil, nil, "", err
	}
	items, nameField = e.project.schemas.namedList(f.shape, op.List)
	if items == nil {
		return nil, nil, "", refusef("list: %s has no list %q of named entries", defName(f.shape), op.List)
	}
	return f, items, nameField, nil
}

// namedList returns the shape of a list's entries and the field that names
// them; nil when the field is no such list.
func (s *Schemas) namedList(n *shape, field string) (items *shape, nameField string) {
	list := s.resolve(n.Properties[field])
	if list == nil || list.Items == nil {
		return nil, ""
	}
	item := s.resolve(list.Items)
	switch {
	case item == nil:
		return nil, ""
	case item.def == defStep:
		return item, "id"
	case item.Properties["name"] != nil:
		return item, "name"
	}
	return nil, ""
}

// upsertEntry adds an entry to a named list, or replaces the one of that
// name, which keeps its identifier and place.
func (e *Editor) upsertEntry(op Operation) error {
	f, items, nameField, err := e.entries(op)
	if err != nil {
		return err
	}
	name, _ := op.Entry[nameField].(string)
	if name == "" {
		return refusef("entry: %q names the entry and is missing", nameField)
	}
	list, _ := f.obj[op.List].([]any)
	at := entryIndex(list, nameField, name)
	draft, _ := clone(op.Entry).(map[string]any)
	var old any
	if at >= 0 {
		old = list[at]
		before, _ := list[at].(map[string]any)
		if id, ok := before["id"].(string); ok && items.owns() {
			draft["id"] = e.aliases.Alias("n", id)
		}
	}
	entry, err := e.adopt(items, draft, old)
	if err != nil {
		return err
	}
	if at >= 0 {
		list[at] = entry
		return nil
	}
	f.obj[op.List] = insertAt(list, position(op.Index), entry)
	return nil
}

// removeEntry removes an entry from a named list.
func (e *Editor) removeEntry(op Operation) error {
	f, _, nameField, err := e.entries(op)
	if err != nil {
		return err
	}
	list, _ := f.obj[op.List].([]any)
	at := entryIndex(list, nameField, op.Name)
	if at < 0 {
		return refusef("name: %q has no entry %q", op.List, op.Name)
	}
	removeAt(f.obj, op.List, list, at)
	return nil
}

// entryIndex finds an entry by name, or returns -1.
func entryIndex(list []any, nameField, name string) int {
	return slices.IndexFunc(list, func(v any) bool {
		entry, _ := v.(map[string]any)
		return entry[nameField] == name
	})
}

// defName names an entity's kind for a message.
func defName(n *shape) string {
	if n.def == "" {
		return "this entry"
	}
	return "a " + n.def
}

// number returns a JSON number.
func number(n int) json.Number { return json.Number(strconv.Itoa(n)) }

// unescape reads one step of a JSON Pointer.
func unescape(step string) string { return strings.NewReplacer("~1", "/", "~0", "~").Replace(step) }
