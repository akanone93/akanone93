// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"errors"
	"fmt"
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// Problem says why an operation was not applied, in words for the model.
type Problem struct {
	// Operation is the operation's position in the answer, from 1.
	Operation int
	Message   string
	// Forbidden is true when AI must never do this (AI-042): a model that
	// insists fails the request.
	Forbidden bool
}

// refused is a problem as an error inside this package.
type refused struct {
	message   string
	forbidden bool
}

// Error returns the message.
func (r refused) Error() string { return r.message }

// refusef words a problem.
func refusef(format string, args ...any) error { return refused{message: fmt.Sprintf(format, args...)} }

// forbidden words a problem with something AI must never do.
func forbidden(message string) error { return refused{message: message, forbidden: true} }

// Editor applies operations to a project. Its project changes; the one it
// started from is kept to compare with. It is not safe for concurrent use.
type Editor struct {
	base    *Project
	project *Project
	aliases *Aliases
	// touched are the paths of the documents changed since Touched was
	// called last.
	touched map[string]bool
}

// NewEditor returns an editor for a copy of base.
func NewEditor(base *Project, aliases *Aliases) *Editor {
	return &Editor{base: base, project: base.Clone(), aliases: aliases, touched: map[string]bool{}}
}

// Project returns the project as edited so far.
func (e *Editor) Project() *Project { return e.project }

// Touched returns the paths of the documents changed since the last call, in
// order.
func (e *Editor) Touched() []string {
	paths := slices.Sorted(maps.Keys(e.touched))
	clear(e.touched)
	return paths
}

// Apply applies the operations in order and returns the ones it could not
// apply. Each stands alone: one that fails changes nothing, and the rest
// still apply, so a repair adds only what is missing.
func (e *Editor) Apply(operations []any) ([]Problem, error) {
	var problems []Problem
	for i, v := range operations {
		op, err := ParseOperation(v)
		if err == nil {
			err = e.one(op)
			if d := e.project.touched; d != nil && err == nil {
				e.touched[d.Path] = true
			}
			e.project.reindex()
		}
		var refusal refused
		switch {
		case errors.As(err, &refusal):
			problems = append(problems, Problem{Operation: i + 1, Message: refusal.message, Forbidden: refusal.forbidden})
		case err != nil:
			return nil, fmt.Errorf("ops.Apply: %w", err)
		}
	}
	return problems, nil
}

// one applies one operation. It works on copies until nothing can fail.
func (e *Editor) one(op Operation) error {
	switch op.Op {
	case OpCreateDocument:
		return e.createDocument(op)
	case OpInsertNode:
		return e.insertNode(op)
	case OpReplaceNode:
		return e.replaceNode(op)
	case OpMoveNode:
		return e.moveNode(op)
	case OpSetValue:
		return e.setValue(op)
	case OpUnsetValue:
		return e.unsetValue(op)
	case OpDeleteNode:
		return e.deleteNode(op)
	case OpUpsertEntry:
		return e.upsertEntry(op)
	default:
		return e.removeEntry(op)
	}
}

// adopt prepares a value the model wrote for a place of shape n where old
// stands now, or nil: a copy with identifiers for aliases, with what was
// withheld from the model, and without anything it must not write.
func (e *Editor) adopt(n *shape, value, old any) (any, error) {
	value, err := e.project.normal(value)
	if err != nil {
		return nil, err
	}
	holder := map[string]any{"value": value}
	s := e.project.schemas
	var problems []string
	var failure error
	if s.isID(n) {
		id, problem, err := e.aliases.identifier(place{field: "value", value: value})
		if problem != "" {
			problems = append(problems, problem)
		}
		holder["value"], failure = id, err
	} else {
		problems, failure = e.aliases.resolve(n, holder["value"])
	}
	if failure != nil {
		return nil, fmt.Errorf("mint an identifier: %w", failure)
	}
	walker{schemas: s, object: func(n *shape, obj map[string]any) {
		problems = append(problems, e.check(n, obj)...)
	}}.walk(n, holder["value"])
	if len(problems) > 0 {
		return nil, refusef("%s", strings.Join(problems, "; "))
	}
	e.project.restore(n, holder["value"], old)
	return holder["value"], nil
}

// normal returns a copy of a value in canonical form, as the draft stores
// it, so that 1.0 and 1 do not differ.
func (p *Project) normal(value any) (any, error) {
	data, err := jcs.Marshal(value)
	if err != nil {
		return nil, refusef("the value is not valid JSON: %v", err)
	}
	out, err := jcs.Parse(data, p.depth)
	if err != nil {
		return nil, refusef("the value cannot be read: %v", err)
	}
	return out, nil
}

// personal are the fields only a person writes: waiving an accessibility
// finding needs a permission and a reason of its own (A11Y-008), and an
// experiment's subtrees are set up with the experiment (ABT-001).
var personal = []string{"a11yWaivers", "experiment", "control", "variants"}

// check refuses the fields only a person writes, and fills the version of a
// component instance.
func (e *Editor) check(n *shape, obj map[string]any) []string {
	if n.def == defComponentRef {
		// Only the current version of a component can be built (SCH-030).
		id, _ := obj["id"].(string)
		if c := e.project.ByID(id); c != nil && c.Tree["version"] != nil {
			obj["version"] = c.Tree["version"]
		}
		return nil
	}
	var problems []string
	for _, field := range personal {
		if _, has := obj[field]; has && n.Properties[field] != nil {
			problems = append(problems, fmt.Sprintf("%q is set by a person, not by AI; leave it out", field))
		}
	}
	return problems
}

// id resolves the alias of an existing entity, or of one created before.
func (e *Editor) id(field, alias string) (string, error) {
	if id, ok := e.aliases.Known(alias); ok {
		return id, nil
	}
	return "", refusef("%s: there is no %q", field, alias)
}

// nodeAt finds the node an alias names and its document.
func (e *Editor) nodeAt(field, alias string) (*Document, site, error) {
	id, err := e.id(field, alias)
	if err != nil {
		return nil, site{}, err
	}
	if d := e.project.docs[e.project.index[id]]; d != nil {
		if at, ok := locate(d.Tree, id); ok {
			e.project.touched = d
			return d, at, nil
		}
	}
	return nil, site{}, refusef("%s: %q is not a node", field, alias)
}

// createDocument adds a page, an action graph or a component. One that this
// request created before is replaced: a model that repairs its page often
// says all of it again.
func (e *Editor) createDocument(op Operation) error {
	kind, _ := op.Document["kind"].(string)
	key, _ := op.Document["key"].(string)
	file, err := e.newPath(schema.DocumentKind(kind), op.Plugin, key)
	if err != nil {
		return err
	}
	for _, field := range []string{"$schema", "schemaVersion", "version"} {
		delete(op.Document, field)
	}
	place, _ := schema.PlaceOf(file)
	adopted, err := e.adopt(e.project.schemas.kinds[place.Kind], op.Document, nil)
	if err != nil {
		return err
	}
	earlier := e.project.docs[file]
	var replaced any
	if earlier != nil {
		replaced = earlier.Tree
	}
	if err := e.unused(e.project.schemas.kinds[place.Kind], adopted, replaced); err != nil {
		return err
	}
	tree, _ := adopted.(map[string]any)
	tree["schemaVersion"] = schema.CurrentVersion
	if place.Kind == schema.KindComponent {
		tree["version"] = number(1)
	}
	if earlier != nil {
		e.project.replace(earlier, tree)
		return nil
	}
	return e.project.create(file, tree)
}

// replace puts a new tree in place of a document's, and its identifier in
// the plugin's list of pages.
func (p *Project) replace(d *Document, tree map[string]any) {
	if manifest := p.docs[manifestPath(d.Place.Plugin)]; manifest != nil && d.Place.Kind == schema.KindPage {
		pages, _ := manifest.Tree["pages"].([]any)
		pages = slices.Clone(pages)
		if i := slices.Index(pages, any(d.ID())); i >= 0 {
			pages[i] = tree["id"]
		}
		manifest.Tree["pages"] = pages
	}
	d.Tree = tree
	p.touched = d
}

// create adds a document, and a page also to its plugin's manifest, which
// lists the pages.
func (p *Project) create(file string, tree map[string]any) error {
	place, ok := schema.PlaceOf(file)
	if !ok || p.schemas.kinds[place.Kind] == nil {
		return refusef("%s is no place for a document", file)
	}
	doc := &Document{Path: file, Place: place, Tree: tree}
	if place.Kind == schema.KindPage {
		manifest := p.docs[manifestPath(place.Plugin)]
		if manifest == nil {
			return refusef("the plugin %q is gone", place.Plugin)
		}
		pages, _ := manifest.Tree["pages"].([]any)
		manifest.Tree["pages"] = append(slices.Clone(pages), doc.ID())
	}
	p.docs[file] = doc
	p.touched = doc
	return nil
}

// newPath returns where a new document goes, or why it cannot.
func (e *Editor) newPath(kind schema.DocumentKind, plugin, key string) (string, error) {
	if !schema.ValidKey(key) {
		return "", refusef("the document's key %q must be lower-case words joined by hyphens", key)
	}
	if plugin != "" && e.project.docs[manifestPath(plugin)] == nil {
		return "", refusef("there is no plugin %q", plugin)
	}
	dir := "plugins/" + plugin + "/"
	var file string
	switch {
	case kind == schema.KindPage && plugin != "":
		file = dir + "pages/" + key + ".page.json"
	case kind == schema.KindActionGraph && plugin != "":
		file = dir + "actions/" + key + ".graph.json"
	case kind == schema.KindComponent && plugin != "":
		file = dir + "components/" + key + ".component.json"
	case kind == schema.KindComponent:
		file = "components/" + key + ".component.json"
	case kind == schema.KindPage || kind == schema.KindActionGraph:
		return "", refusef(`createDocument needs "plugin", the key of the plugin the document goes to`)
	default:
		return "", refusef(`the document's kind must be "page", "actionGraph" or "component", not %q`, kind)
	}
	if e.base.docs[file] != nil {
		return "", refusef("%s exists already; choose another key or change the existing document", file)
	}
	return file, nil
}

// manifestPath returns the path of a plugin's manifest.
func manifestPath(plugin string) string { return "plugins/" + plugin + "/plugin.json" }

// insertNode adds a subtree below a node.
func (e *Editor) insertNode(op Operation) error {
	_, at, err := e.nodeAt("parent", op.Parent)
	if err != nil {
		return err
	}
	list, err := e.takes(at.node, op.Slot)
	if err != nil {
		return err
	}
	node, err := e.adoptNode(op.Node, nil)
	if err != nil {
		return err
	}
	attach(at.node, op.Slot, list, position(op.Index), node)
	return nil
}

// adoptNode prepares a subtree that takes the place of old, or a new one
// when old is nil.
func (e *Editor) adoptNode(node, old map[string]any) (map[string]any, error) {
	n := e.project.schemas.defs[defNode]
	adopted, err := e.adopt(n, node, old)
	if err != nil {
		return nil, err
	}
	if err := e.unused(n, adopted, old); err != nil {
		return nil, err
	}
	out, _ := adopted.(map[string]any)
	return out, nil
}

// unused checks that no entity of a value exists already, except inside the
// value it replaces, and that none is there twice.
func (e *Editor) unused(n *shape, value, old any) error {
	replaced := e.project.schemas.entities(n, old)
	seen := map[string]bool{}
	for _, id := range e.project.schemas.entities(n, value) {
		if seen[id] {
			return refusef("%s names two entities; every new entity needs a name of its own", e.aliases.Alias("n", id))
		}
		seen[id] = true
		if f := e.project.entity(id); f != nil && !slices.Contains(replaced, id) {
			return refusef("%s exists already; say it again with replaceNode, move it with moveNode, and name new entities with @", e.aliases.Alias("n", id))
		}
	}
	return nil
}

// takes checks that a node takes another one in a slot, or among its
// children, and reports whether that place holds a list.
func (e *Editor) takes(parent map[string]any, slot string) (list bool, err error) {
	if slot == "" {
		if typ, ok := parent["type"].(string); ok {
			if w, known := registry.LookupWidget(typ); known && w.Children == nil {
				return false, refusef("%s takes no children%s", typ, slotHint(w))
			}
		}
		return true, nil
	}
	list, err = e.slotIsList(parent, slot)
	if err != nil || list {
		return list, err
	}
	if slots, _ := parent["slots"].(map[string]any); slots[slot] != nil {
		return false, refusef("slot %q holds a node already; replace or delete it", slot)
	}
	return false, nil
}

// slotIsList reports whether a slot of a widget or component takes several
// nodes.
func (e *Editor) slotIsList(parent map[string]any, slot string) (bool, error) {
	if ref, ok := parent["component"].(map[string]any); ok {
		id, _ := ref["id"].(string)
		c := e.project.ByID(id)
		if c == nil {
			return false, nil // the compiler reports the unknown component
		}
		declared, _ := c.Tree["slots"].([]any)
		for _, d := range declared {
			if s, _ := d.(map[string]any); s["name"] == slot {
				multiple, _ := s["multiple"].(bool)
				return multiple, nil
			}
		}
		return false, refusef("the component has no slot %q", slot)
	}
	typ, _ := parent["type"].(string)
	w, known := registry.LookupWidget(typ)
	if !known {
		return false, nil // the compiler reports the unknown widget
	}
	s, ok := w.Slot(slot)
	if !ok {
		return false, refusef("%s has no slot %q%s", typ, slot, slotHint(w))
	}
	return s.List, nil
}

// slotHint says which slots a widget has, to end a message with.
func slotHint(w registry.Widget) string {
	names := make([]string, len(w.Slots))
	for i, s := range w.Slots {
		names[i] = s.Name
	}
	switch {
	case w.Children != nil:
		return `; leave out "slot" to put the node among its children`
	case len(names) == 0:
		return " and has no slots; wrap it instead"
	}
	return "; name one of its slots: " + strings.Join(names, ", ")
}

// position returns an index, or -1 for the end.
func position(index *int) int {
	if index == nil {
		return -1
	}
	return *index
}

// replaceNode puts a subtree where a node was.
func (e *Editor) replaceNode(op Operation) error {
	d, at, err := e.nodeAt("target", op.Target)
	if err != nil {
		return err
	}
	if at.variant {
		return refusef("an experiment's subtrees are set up by a person; change the nodes inside")
	}
	node, err := e.adoptNode(op.Node, at.node)
	if err != nil {
		return err
	}
	put(d.Tree, at, node)
	return nil
}

// moveNode moves a node with its subtree inside its document.
func (e *Editor) moveNode(op Operation) error {
	d, at, err := e.nodeAt("target", op.Target)
	if err != nil {
		return err
	}
	pd, parent, err := e.nodeAt("parent", op.Parent)
	switch {
	case err != nil:
		return err
	case at.parent == nil || at.variant:
		return refusef("target: the root of a tree cannot be moved")
	case pd != d:
		return refusef("a node stays in its document; delete it there and insert it here")
	}
	inside := !eachNode(at, func(s site) bool { return nodeID(s.node) != nodeID(parent.node) })
	if inside {
		return refusef("a node cannot move into itself")
	}
	same := at.slot == op.Slot && nodeID(at.parent) == nodeID(parent.node)
	list := true
	if !same {
		if list, err = e.takes(parent.node, op.Slot); err != nil {
			return err
		}
	} else if at.index < 0 {
		return nil // the only node of its slot is where it is
	}
	detach(at)
	attach(parent.node, op.Slot, list, position(op.Index), at.node)
	return nil
}

// deleteNode removes a node with its subtree.
func (e *Editor) deleteNode(op Operation) error {
	_, at, err := e.nodeAt("target", op.Target)
	if err != nil {
		return err
	}
	if at.parent == nil || at.variant {
		return refusef("the root of a tree cannot be deleted; replace it")
	}
	detach(at)
	return nil
}
