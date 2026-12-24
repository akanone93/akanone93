// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"errors"
	"reflect"
	"slices"
)

// Conflict says why an accepted change does not fit the current draft.
type Conflict struct {
	// Change is the change's ID.
	Change int
	Reason string
}

// Accept applies the chosen changes of a proposal to the current project and
// returns the result; current stays as it is. A change whose target is gone
// or whose old value differs is a conflict (AI-005): it is left out with its
// whole group, so nobody's later edit is overwritten and no half of a group
// lands. A change that is already there counts as applied.
func Accept(current *Project, changes []Change, chosen func(Change) bool) (*Project, []Conflict) {
	dropped := map[int]bool{}
	var conflicts []Conflict
	for {
		out := current.Clone()
		clash := false
		for _, c := range changes {
			if dropped[c.Group] || !chosen(c) {
				continue
			}
			var refusal refused
			if err := out.accept(c); errors.As(err, &refusal) {
				conflicts = append(conflicts, Conflict{Change: c.ID, Reason: refusal.message})
				dropped[c.Group], clash = true, true
			}
		}
		if !clash {
			out.indexAnew()
			return out, conflicts
		}
	}
}

// accept applies one change to the project.
func (p *Project) accept(c Change) error {
	if c.Op == OpCreateDocument {
		return p.acceptDocument(c)
	}
	d := p.docs[c.File]
	if d == nil {
		return refusef("%s is gone", c.File)
	}
	switch c.Op {
	case OpInsertNode:
		return acceptInsert(d, c)
	case OpMoveNode:
		return acceptMove(d, c)
	case OpReplaceNode, OpDeleteNode:
		return acceptSubtree(d, c)
	case OpSetValue, OpUnsetValue:
		return p.acceptValue(d, c)
	case OpUpsertEntry, OpRemoveEntry:
		return p.acceptEntry(d, c)
	}
	return refusef("there is no operation %q", c.Op)
}

// acceptDocument adds a new document.
func (p *Project) acceptDocument(c Change) error {
	if p.docs[c.File] != nil {
		return refusef("%s exists already", c.File)
	}
	tree, ok := clone(c.After).(map[string]any)
	if !ok {
		return refusef("the proposal holds no document for %s", c.File)
	}
	return p.create(c.File, tree)
}

// acceptInsert adds a new subtree.
func acceptInsert(d *Document, c Change) error {
	parent, ok := locate(d.Tree, c.Target)
	if !ok {
		return refusef("the element it goes into is gone")
	}
	if _, exists := locate(d.Tree, c.Node); exists {
		return refusef("the element is there already")
	}
	node, _ := clone(c.After).(map[string]any)
	return settle(parent.node, c, node)
}

// acceptMove moves a node.
func acceptMove(d *Document, c Change) error {
	at, okNode := locate(d.Tree, c.Node)
	parent, okParent := locate(d.Tree, c.Target)
	was, _ := c.Before.(map[string]any)
	switch {
	case !okNode || at.parent == nil:
		return refusef("the element is gone")
	case !okParent:
		return refusef("the element it goes into is gone")
	case was["parent"] != nodeID(at.parent) || was["slot"] != at.slot:
		return refusef("the element has been moved in the meantime")
	}
	outside := eachNode(at, func(s site) bool { return nodeID(s.node) != c.Target })
	if !outside {
		return refusef("the element it goes into is now inside it")
	}
	detach(at)
	return settle(parent.node, c, at.node)
}

// settle puts a node where a change says: after the sibling it follows, at
// the first place if it follows none, or at its index if that sibling is
// gone.
func settle(parent map[string]any, c Change, node map[string]any) error {
	siblings := slices.DeleteFunc(below(parent), func(s site) bool { return s.variant || s.slot != c.Slot })
	if c.Index == single {
		if len(siblings) > 0 {
			return refusef("the slot %q holds another element now", c.Slot)
		}
		attach(parent, c.Slot, false, single, node)
		return nil
	}
	index := c.Index
	if after := slices.IndexFunc(siblings, func(s site) bool { return nodeID(s.node) == c.Follows }); c.Follows == "" {
		index = 0
	} else if after >= 0 {
		index = after + 1
	}
	attach(parent, c.Slot, true, index, node)
	return nil
}

// acceptSubtree replaces or deletes a node that did not change since.
func acceptSubtree(d *Document, c Change) error {
	at, ok := locate(d.Tree, c.Target)
	if !ok {
		return refusef("the element is gone")
	}
	if !reflect.DeepEqual(any(at.node), c.Before) {
		return refusef("the element or something inside it has changed in the meantime")
	}
	if c.Op == OpDeleteNode {
		if at.parent == nil {
			return refusef("the root of a tree cannot be deleted")
		}
		detach(at)
		return nil
	}
	node, _ := clone(c.After).(map[string]any)
	put(d.Tree, at, node)
	return nil
}

// acceptValue sets or removes one value that did not change since.
func (p *Project) acceptValue(d *Document, c Change) error {
	f := p.schemas.find(p.schemas.kinds[d.Place.Kind], d.Tree, c.Target)
	if f == nil {
		return refusef("the element is gone")
	}
	steps, err := splitPointer(c.Path)
	if err != nil {
		return err
	}
	now, exists := lookup(f.obj, steps)
	switch {
	case exists == (c.Op == OpSetValue) && reflect.DeepEqual(now, c.After):
		return nil // it is that way already
	case !reflect.DeepEqual(now, c.Before):
		return refusef("%s has changed in the meantime", c.Path)
	case c.Op == OpUnsetValue:
		remove(f.obj, steps)
		return nil
	}
	return assign(f.obj, steps, clone(c.After))
}

// lookup returns the value at a path below obj.
func lookup(obj map[string]any, steps []string) (any, bool) {
	v, ok := obj[steps[0]]
	if !ok || len(steps) == 1 {
		return v, ok
	}
	inner, isObject := v.(map[string]any)
	if !isObject {
		return nil, false
	}
	return lookup(inner, steps[1:])
}

// acceptEntry adds, replaces or removes one entry of a named list.
func (p *Project) acceptEntry(d *Document, c Change) error {
	f := p.schemas.find(p.schemas.kinds[d.Place.Kind], d.Tree, c.Target)
	if f == nil {
		return refusef("the element is gone")
	}
	steps, err := splitPointer(c.Path)
	if err != nil {
		return err
	}
	field := steps[0]
	_, nameField := p.schemas.namedList(f.shape, field)
	if nameField == "" {
		return refusef("%s is no list of named entries", c.Path)
	}
	list, _ := f.obj[field].([]any)
	at := entryIndex(list, nameField, c.Name)
	var now any
	if at >= 0 {
		now = list[at]
	}
	switch {
	case reflect.DeepEqual(now, c.After):
		return nil // it is that way already
	case !reflect.DeepEqual(now, c.Before):
		return refusef("%q has changed in the meantime", c.Name)
	case c.Op == OpRemoveEntry:
		removeAt(f.obj, field, list, at)
		return nil
	case at >= 0:
		list[at] = clone(c.After)
		return nil
	}
	index := c.Index
	if c.Follows == "" {
		index = 0
	} else if after := entryIndex(list, nameField, c.Follows); after >= 0 {
		index = after + 1
	}
	f.obj[field] = insertAt(list, index, clone(c.After))
	return nil
}

// removeAt removes an entry of a list, and the list when it was the last.
func removeAt(obj map[string]any, field string, list []any, at int) {
	if len(list) == 1 {
		delete(obj, field)
		return
	}
	obj[field] = slices.Delete(slices.Clone(list), at, at+1)
}
