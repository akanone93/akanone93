// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package frame

import (
	"fmt"
	"regexp"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// typeName matches the names inside a type expression such as
// `list<EdgeInsets?>`.
var typeName = regexp.MustCompile(`[A-Za-z][A-Za-z0-9]*`)

// Details writes the full description of the named widgets, actions, value
// types and enums, followed by every type and enum they use that known does
// not hold yet. It adds what it wrote to known, so a conversation carries
// each item once, and returns the names nothing is known by.
func Details(names []string, known map[string]bool) (text string, unknown []string) {
	var b strings.Builder
	queue := append([]string(nil), names...)
	for i := 0; i < len(queue); i++ {
		name := queue[i]
		if known[name] {
			continue
		}
		block, uses, ok := describe(name)
		if !ok {
			// Only a name the caller asked for can be unknown; the names a
			// block uses are looked up before they are queued.
			if i < len(names) {
				unknown = append(unknown, name)
			}
			continue
		}
		known[name] = true
		b.WriteString(block)
		queue = append(queue, uses...)
	}
	return b.String(), unknown
}

// describe renders one item and names the types and enums it uses.
func describe(name string) (block string, uses []string, ok bool) {
	if w, found := registry.LookupWidget(name); found {
		block, uses = widgetBlock(w)
		return block, uses, true
	}
	if a, found := registry.LookupAction(name); found && !slices.Contains(parked, a.Phase) {
		block, uses = actionBlock(a)
		return block, uses, true
	}
	if t, found := registry.LookupValueType(name); found {
		block, uses = typeBlock(t)
		return block, uses, true
	}
	if e, found := registry.LookupEnum(name); found {
		return enumBlock(e), nil, true
	}
	return "", nil, false
}

// widgetBlock renders a widget with its props, events, slots and children.
func widgetBlock(w registry.Widget) (string, []string) {
	var b strings.Builder
	var uses []string
	fmt.Fprintf(&b, "widget %s: %s\n", w.Type, oneLine(w.Description))
	if len(w.TypeParameters) > 0 {
		fmt.Fprintf(&b, "  type parameters: %s\n", strings.Join(w.TypeParameters, ", "))
	}
	for _, p := range w.Props {
		if p.Deprecated != nil {
			continue
		}
		notes := []string{oneLine(p.Description), bounds(p.Constraints)}
		if !p.Bindable {
			notes = append(notes, "literal only")
		}
		if p.RequiredWith != "" {
			notes = append(notes, "required with "+p.RequiredWith)
		}
		b.WriteString("  prop " + member(p.Name, p.Type, p.Required, p.Default, notes))
		uses = append(uses, typesIn(p.Type)...)
	}
	for _, e := range w.Events {
		if e.Deprecated != nil {
			continue
		}
		line := "  event " + e.Name
		if e.Payload != "" {
			line += "(event: " + e.Payload + ")"
			uses = append(uses, typesIn(e.Payload)...)
		}
		b.WriteString(line + note([]string{oneLine(e.Description)}) + "\n")
	}
	for _, s := range w.Slots {
		if s.Deprecated == nil {
			b.WriteString("  slot " + s.Name + ": " + slotHolds(s) + note([]string{oneLine(s.Description)}) + "\n")
		}
	}
	if c := w.Children; c != nil {
		b.WriteString("  children: " + childrenHold(*c) + "\n")
	}
	return b.String(), uses
}

// actionBlock renders an action with its inputs, output and branches.
func actionBlock(a registry.Action) (string, []string) {
	var b strings.Builder
	var uses []string
	fmt.Fprintf(&b, "action %s: %s\n", a.Name, oneLine(a.Description))
	for _, in := range a.Inputs {
		notes := []string{oneLine(in.Description)}
		if in.Ref != "" {
			notes = append(notes, "names: "+in.Ref)
		}
		b.WriteString("  input " + member(in.Name, in.Type, in.Required, in.Default, notes))
		uses = append(uses, typesIn(in.Type)...)
	}
	if a.Output != "" {
		fmt.Fprintf(&b, "  output: %s\n", a.Output)
		uses = append(uses, typesIn(a.Output)...)
	}
	if len(a.Branches) > 0 {
		fmt.Fprintf(&b, "  branches: %s\n", strings.Join(a.Branches, ", "))
	}
	if a.BranchesFrom != "" {
		fmt.Fprintf(&b, "  branches: one per value of %s\n", a.BranchesFrom)
	}
	return b.String(), uses
}

// typeBlock renders a value type with its fields and constants.
func typeBlock(t registry.ValueType) (string, []string) {
	var b strings.Builder
	var uses []string
	fmt.Fprintf(&b, "type %s: %s\n", t.Name, oneLine(t.Description))
	for _, f := range t.Fields {
		if f.Deprecated != nil {
			continue
		}
		b.WriteString("  field " + member(f.Name, f.Type, f.Required, f.Default, []string{oneLine(f.Description)}))
		uses = append(uses, typesIn(f.Type)...)
	}
	if len(t.Constants) > 0 {
		names := make([]string, len(t.Constants))
		for i, c := range t.Constants {
			names[i] = strconv.Quote(c.Name)
		}
		fmt.Fprintf(&b, "  or one of the names: %s\n", strings.Join(names, " "))
	}
	return b.String(), uses
}

// enumBlock renders an enum on one line.
func enumBlock(e registry.Enum) string {
	var names []string
	for _, v := range e.Values {
		if v.Deprecated == nil {
			names = append(names, strconv.Quote(v.Name))
		}
	}
	return fmt.Sprintf("enum %s: %s\n", e.Name, strings.Join(names, " "))
}

// member renders `name: type = default -- notes`, with a question mark on
// what may be left out, as TypeScript writes it.
func member(name, typ string, required bool, def string, notes []string) string {
	line := name
	if !required {
		line += "?"
	}
	line += ": " + typ
	if def != "" {
		line += " = " + def
	}
	return line + note(notes) + "\n"
}

// note joins the non-empty notes behind a dash.
func note(notes []string) string {
	var kept []string
	for _, n := range notes {
		if n != "" {
			kept = append(kept, n)
		}
	}
	if len(kept) == 0 {
		return ""
	}
	return " -- " + strings.Join(kept, "; ")
}

// bounds describes the constraints of a literal.
func bounds(c registry.Constraints) string {
	var parts []string
	for _, b := range []struct {
		label string
		bound registry.Bound
	}{{"min ", c.Min}, {"max ", c.Max}, {"min length ", c.MinLength}, {"max length ", c.MaxLength}} {
		if b.bound.Set {
			parts = append(parts, b.label+strconv.FormatFloat(b.bound.Value, 'f', -1, 64))
		}
	}
	if c.Pattern != "" {
		parts = append(parts, "matches "+c.Pattern)
	}
	return strings.Join(parts, ", ")
}

// slotHolds describes what a slot takes.
func slotHolds(s registry.Slot) string {
	holds := "one node"
	if s.List {
		holds = "a list of nodes"
	}
	if s.Template {
		holds += ", built per item with `item` and `index`"
	}
	if s.Required {
		holds += ", required"
	}
	return holds
}

// childrenHold describes the size of a children list.
func childrenHold(c registry.Children) string {
	switch {
	case c.Max == 0 && c.Min == 0:
		return "any number of nodes"
	case c.Max == 0:
		return fmt.Sprintf("at least %d nodes", c.Min)
	case c.Min == c.Max:
		return fmt.Sprintf("exactly %d nodes", c.Min)
	default:
		return fmt.Sprintf("%d to %d nodes", c.Min, c.Max)
	}
}

// typesIn returns the value types and enums a type expression names.
func typesIn(expr string) []string {
	var out []string
	for _, name := range typeName.FindAllString(expr, -1) {
		_, isType := registry.LookupValueType(name)
		_, isEnum := registry.LookupEnum(name)
		if isType || isEnum {
			out = append(out, name)
		}
	}
	return out
}
