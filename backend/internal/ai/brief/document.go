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
)

// focused writes the document of the focus and what is selected in it.
func (b *Brief) focused(room int) (string, error) {
	if b.in.Focus.Document == "" {
		return "", nil
	}
	alias := b.in.Aliases.Alias("n", b.in.Focus.Document)
	tree, d := b.in.Aliases.ShowEntity(b.in.Project, alias)
	if tree == nil {
		return "", fmt.Errorf("brief: the project has no document %s", b.in.Focus.Document)
	}
	if err := guardValue(d.Path, tree); err != nil {
		return "", err
	}
	text, whole := show(tree, room)
	out := "# The document to edit: " + title(alias, d) + "\n" + text + "\n"
	if len(b.in.Focus.Nodes) == 0 {
		return out, nil
	}
	aliases := make([]string, len(b.in.Focus.Nodes))
	for i, id := range b.in.Focus.Nodes {
		aliases[i] = b.in.Aliases.Alias("n", id)
	}
	out += "# The selection: " + strings.Join(aliases, ", ") + "\n"
	if whole {
		return out, nil
	}
	left := max(room-len(out), room/4)
	for _, a := range aliases {
		node, _ := b.in.Aliases.ShowEntity(b.in.Project, a)
		if node == nil {
			return "", fmt.Errorf("brief: the document has no selected node %s", a)
		}
		text, _ := show(node, left/len(aliases))
		out += text + "\n"
	}
	return out, nil
}

// title names a document for a reader.
func title(alias string, d *ops.Document) string {
	return fmt.Sprintf("%s %s %s", d.Place.Kind, alias, name(d))
}

// Details writes the items asked for in full: a document, a node or an entry
// by its alias or name, a function with its input and output, or a list with
// a word to look for. It shows them as they are in the given project, which
// is the edited one during a repair. It returns the names it does not know.
func (b *Brief) Details(p *ops.Project, names []string) (text string, unknown []string, err error) {
	var out strings.Builder
	for _, asked := range names {
		room := b.in.Budget/2 - out.Len()
		part, err := b.detail(p, strings.TrimSpace(asked), max(room, b.in.Budget/8))
		if err != nil {
			return "", nil, err
		}
		if part == "" {
			unknown = append(unknown, asked)
			continue
		}
		out.WriteString(part)
	}
	return out.String(), unknown, nil
}

// detail writes one item, or nothing when there is none of that name.
func (b *Brief) detail(p *ops.Project, asked string, room int) (string, error) {
	word, rest, _ := strings.Cut(asked, " ")
	list := slices.IndexFunc(b.sections, func(s *section) bool { return word == s.name || word+"s" == s.name })
	name := asked
	if list >= 0 {
		name = rest // "page checkout" is the page of that name
	}
	if tree, d := b.in.Aliases.ShowEntity(p, b.find(p, name)); tree != nil {
		return b.entity(tree, d, room)
	}
	if text, err := b.function(name, room); text != "" || err != nil {
		return text, err
	}
	if list >= 0 {
		return b.section(b.sections[list], matching(b.sections[list].entries, rest), room)
	}
	for _, s := range b.sections {
		for _, e := range s.entries {
			if line := e.line(); strings.HasPrefix(line, asked+" ") || strings.HasPrefix(line, asked+":") || firstWord(e.search) == asked {
				return "## " + s.name + "\n" + line + "\n", guardText(s.name, line)
			}
		}
	}
	return "", nil
}

// matching returns the entries that hold every word of a search.
func matching(entries []entry, words string) []entry {
	var out []entry
	for _, e := range entries {
		text := strings.ToLower(e.search)
		if !slices.ContainsFunc(strings.Fields(strings.ToLower(words)), func(w string) bool { return !strings.Contains(text, w) }) {
			out = append(out, e)
		}
	}
	return out
}

// find returns the alias of what a model asks for: an alias, or the name or
// key of a document.
func (b *Brief) find(p *ops.Project, asked string) string {
	if _, ok := b.in.Aliases.Known(asked); ok {
		return asked
	}
	var found *ops.Document
	for _, file := range p.Paths() {
		d := p.Document(file)
		if !b.usable(d) {
			continue
		}
		if name(d) == asked {
			return b.alias(d.Tree)
		}
		if str(d.Tree, "key") == asked && (found == nil || d.Place.Plugin == b.in.Focus.Plugin) {
			found = d
		}
	}
	if found == nil {
		return ""
	}
	return b.alias(found.Tree)
}

// entity writes a document or a part of one.
func (b *Brief) entity(tree map[string]any, d *ops.Document, room int) (string, error) {
	if err := guardValue(d.Path, tree); err != nil {
		return "", err
	}
	text, _ := show(tree, room)
	alias := str(tree, "id")
	if head := b.in.Aliases.Alias("n", d.ID()); head != alias {
		return fmt.Sprintf("## %s in %s\n%s\n", alias, title(head, d), text), nil
	}
	return "## " + title(alias, d) + "\n" + text + "\n", nil
}

// function writes a function with the schemas of its input and output.
func (b *Brief) function(asked string, room int) (string, error) {
	if strings.ContainsAny(asked, `/\`) {
		return "", nil
	}
	dir := path.Join("functions", asked)
	doc, err := b.file(path.Join(dir, "function.json"))
	if doc == nil || err != nil {
		return "", err
	}
	out := "## function " + functionLine(doc) + "\n"
	for _, side := range []string{"input", "output"} {
		s, err := b.file(path.Join(dir, "target/plux", side+".schema.json"))
		if err != nil {
			return "", err
		}
		if s == nil {
			continue
		}
		delete(s, "$schema")
		if err := guardValue(dir, s); err != nil {
			return "", err
		}
		text := compact(s)
		if len(text) > room {
			text = clip(text)
		}
		out += side + ": " + text + "\n"
	}
	return out, nil
}

// show writes a document or a subtree: whole when it fits, else its fields
// and an outline of its nodes. It reports whether it is whole.
func show(tree map[string]any, room int) (text string, whole bool) {
	var out strings.Builder
	writeValue(&out, tree, 0)
	if out.Len() <= room {
		return out.String(), true
	}
	root, isDocument := tree["root"].(map[string]any)
	out.Reset()
	if isDocument {
		rest := maps.Clone(tree)
		delete(rest, "root")
		writeValue(&out, rest, 0)
		if out.Len() > room/2 {
			text := fields(rest, room/2)
			out.Reset()
			out.WriteString(text)
		}
		out.WriteString("\n")
	} else {
		root = tree
	}
	if !isDocument && tree["type"] == nil && tree["component"] == nil {
		return fields(tree, room), false
	}
	out.WriteString("The nodes in outline; ask for one by its alias to see it in full:\n")
	out.WriteString(outline(root, room-out.Len()))
	return out.String(), false
}

// fields writes an object that is too large field by field: the small ones
// in full, of the others only the size.
func fields(tree map[string]any, room int) string {
	var out strings.Builder
	keys := ordered(tree)
	for i, key := range keys {
		text := compact(tree[key])
		if share := (room - out.Len()) / (len(keys) - i); len(text) > share && len(text) > clipLength {
			switch v := tree[key].(type) {
			case []any:
				text = fmt.Sprintf("(%d entries, not shown)", len(v))
			default:
				text = "(not shown)"
			}
		}
		out.WriteString(key + ": " + text + "\n")
	}
	return strings.TrimSuffix(out.String(), "\n")
}

// outlined is a node on its way into an outline.
type outlined struct {
	depth int
	slot  string
	node  map[string]any
	// inside counts the nodes below it.
	inside int
}

// outline writes one line per node, as deep as the room allows.
func outline(root map[string]any, room int) string {
	var nodes []outlined
	var visit func(node map[string]any, slot string, depth int)
	visit = func(node map[string]any, slot string, depth int) {
		at := len(nodes)
		nodes = append(nodes, outlined{depth: depth, slot: slot, node: node})
		for _, c := range children(node) {
			visit(c.node, c.slot, depth+1)
		}
		nodes[at].inside = len(nodes) - at - 1
	}
	visit(root, "", 0)
	var sizes []int
	lines := make([]string, len(nodes))
	for i, n := range nodes {
		lines[i] = strings.Repeat(" ", n.depth) + n.line()
		if n.depth == len(sizes) {
			sizes = append(sizes, 0)
		}
		sizes[n.depth] += len(lines[i]) + 1
	}
	depth := 0
	for used := sizes[0]; depth+1 < len(sizes) && used+sizes[depth+1] <= room; depth++ {
		used += sizes[depth+1]
	}
	var out strings.Builder
	for i, n := range nodes {
		if n.depth > depth {
			continue
		}
		out.WriteString(lines[i])
		if n.depth == depth && n.inside > 0 {
			fmt.Fprintf(&out, " (%d nodes inside)", n.inside)
		}
		out.WriteString("\n")
	}
	return strings.TrimSuffix(out.String(), "\n")
}

// line names a node: its alias, what it is and the start of its props.
func (n outlined) line() string {
	what := str(n.node, "type")
	if ref, ok := n.node["component"].(map[string]any); ok {
		what = "component " + str(ref, "id")
	}
	line := str(n.node, "id") + " " + what
	if n.slot != "" {
		line = n.slot + ": " + line
	}
	if props, ok := n.node["props"].(map[string]any); ok && len(props) > 0 {
		line += " " + shorten(compact(props), 80)
	}
	return line
}

// shorten cuts a text after some characters.
func shorten(s string, length int) string {
	if r := []rune(s); len(r) > length {
		return string(r[:length]) + "…"
	}
	return s
}

// child is a node with the slot it stands in.
type child struct {
	slot string
	node map[string]any
}

// children returns the nodes directly below a node: its children, then the
// slots by name.
func children(node map[string]any) []child {
	var out []child
	for _, c := range objects(node, "children") {
		out = append(out, child{node: c})
	}
	slots, _ := node["slots"].(map[string]any)
	for _, slot := range slices.Sorted(maps.Keys(slots)) {
		switch v := slots[slot].(type) {
		case map[string]any:
			out = append(out, child{slot: slot, node: v})
		case []any:
			for _, c := range objects(slots, slot) {
				out = append(out, child{slot: slot, node: c})
			}
		}
	}
	return out
}
