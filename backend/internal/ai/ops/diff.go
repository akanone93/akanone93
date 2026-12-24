// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"bytes"
	"encoding/json"
	"fmt"
	"maps"
	"reflect"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/schema"
)

// single is the index of a node in a slot that holds one node.
const single = -1

// Change is one difference a person accepts or rejects (AI-005). It names
// entities by identifier and carries what was there and what is to be there,
// so it can be shown, and applied to a draft that moved on in the meantime.
type Change struct {
	// ID is the change's position in the proposal, from 1.
	ID int `json:"id"`
	// Group joins changes that need each other; they are accepted together.
	// It is the lowest ID in the group.
	Group int `json:"group"`
	// Op is the operation, by the names of Operation.
	Op string `json:"op"`
	// File is the document's path.
	File string `json:"file"`
	// Target is the entity that changes; for insertNode and moveNode it is
	// the new parent, and Node the node.
	Target string `json:"target,omitempty"`
	Node   string `json:"node,omitempty"`
	// Slot is the slot of the parent; empty for its children.
	Slot string `json:"slot,omitempty"`
	// Index is the position in the result; -1 for a slot of one node.
	// Follows is the sibling node or the entry before it; empty for the
	// first place.
	Index   int    `json:"index"`
	Follows string `json:"follows,omitempty"`
	// Path is a JSON Pointer inside the target; for an entry it names the
	// list, and Name the entry.
	Path string `json:"path,omitempty"`
	Name string `json:"name,omitempty"`
	// Before and After are the values; absent for nothing. The Before of a
	// move is the old place: the parent and the slot.
	Before any `json:"before,omitempty"`
	After  any `json:"after,omitempty"`
	// Security says why the change needs a decision of its own (AI-042).
	Security []string `json:"security,omitempty"`
}

// ParseChanges reads changes written as JSON, keeping numbers as written.
func ParseChanges(data []byte) ([]Change, error) {
	d := json.NewDecoder(bytes.NewReader(data))
	d.UseNumber()
	var out []Change
	if err := d.Decode(&out); err != nil {
		return nil, fmt.Errorf("ops.ParseChanges: %w", err)
	}
	return out, nil
}

// Diff lists the changes that turn base into result, in an order in which
// Accept applies them, with their groups and security marks. Accepting all
// of them gives result.
func Diff(base, result *Project) []Change {
	d := &differ{schemas: base.schemas}
	var created, changes []Change
	for _, file := range result.Paths() {
		after := result.docs[file]
		if before := base.docs[file]; before != nil {
			changes = append(changes, d.document(before, after)...)
			continue
		}
		created = append(created, Change{
			Op: OpCreateDocument, File: file, Node: after.ID(), Index: pageIndex(result, after), After: after.Tree,
		})
	}
	// Pages are listed in the order they are created in.
	slices.SortStableFunc(created, func(a, b Change) int { return a.Index - b.Index })
	changes = append(created, changes...)
	slices.SortStableFunc(changes, func(a, b Change) int { return ranks[a.Op] - ranks[b.Op] })
	for i := range changes {
		c := &changes[i]
		c.ID, c.Before, c.After = i+1, clone(c.Before), clone(c.After)
	}
	mark(changes, base)
	group(changes, base)
	return changes
}

// pageIndex returns the position of a page in its plugin's manifest; 0 for
// other documents.
func pageIndex(p *Project, d *Document) int {
	manifest := p.docs[manifestPath(d.Place.Plugin)]
	if manifest == nil {
		return 0
	}
	pages, _ := manifest.Tree["pages"].([]any)
	return max(slices.Index(pages, any(d.ID())), 0)
}

// ranks orders the operations so that each finds what it needs: documents
// and entries before the nodes that use them, removals last. Insertions and
// moves stay in document order among themselves, because each is placed
// after the sibling before it.
var ranks = map[string]int{
	OpCreateDocument: 0, OpUpsertEntry: 1, OpReplaceNode: 2, OpInsertNode: 3, OpMoveNode: 3, OpSetValue: 4, OpUnsetValue: 5, OpDeleteNode: 6, OpRemoveEntry: 7,
}

// differ compares documents.
type differ struct{ schemas *Schemas }

// document compares two versions of a document: its fields, then its nodes.
func (d *differ) document(before, after *Document) []Change {
	kind := after.Place.Kind
	skip := []string{"root"}
	if kind == schema.KindPlugin {
		skip = append(skip, "pages") // follows from the pages created
	}
	out := d.fields(d.schemas.kinds[kind], after.ID(), before.Tree, after.Tree, skip)
	a, okA := rootSite(before.Tree)
	b, okB := rootSite(after.Tree)
	if okA && okB {
		t := &trees{differ: d, before: sites(a), after: sites(b)}
		nodes, ok := t.compare(a.node, b.node)
		if !ok {
			nodes = []Change{replacement(a.node, b.node)}
		}
		out = append(out, nodes...)
	}
	for i := range out {
		out[i].File = after.Path
	}
	return out
}

// mapFields are the objects whose entries are changes of their own, so that
// a person can accept a new title and reject a new colour.
var mapFields = []string{"props", "events", "lifecycle", "triggers", "routeOptions", "security", "capabilities", "responsive"}

// fields compares the fields of two versions of an entity.
func (d *differ) fields(n *shape, target string, before, after map[string]any, skip []string) []Change {
	var out []Change
	for _, key := range union(before, after) {
		a, hasA := before[key]
		b, hasB := after[key]
		if slices.Contains(skip, key) || (hasA == hasB && reflect.DeepEqual(a, b)) {
			continue
		}
		if items, nameField := d.schemas.namedList(n, key); items != nil {
			if entries, ok := entries(target, key, nameField, a, b); ok {
				out = append(out, entries...)
				continue
			}
		}
		mapA, _ := a.(map[string]any)
		mapB, _ := b.(map[string]any)
		if slices.Contains(mapFields, key) && hasA == (len(mapA) > 0) && hasB == (len(mapB) > 0) {
			for _, inner := range union(mapA, mapB) {
				_, innerA := mapA[inner]
				_, innerB := mapB[inner]
				out = append(out, value(target, joinPointer(key, inner), mapA[inner], mapB[inner], innerA, innerB)...)
			}
			continue
		}
		out = append(out, value(target, joinPointer(key), a, b, hasA, hasB)...)
	}
	return out
}

// value returns the change of one value, if it changed.
func value(target, pointer string, a, b any, hasA, hasB bool) []Change {
	switch {
	case hasA == hasB && reflect.DeepEqual(a, b):
		return nil
	case hasB:
		return []Change{{Op: OpSetValue, Target: target, Path: pointer, Before: a, After: b}}
	default:
		return []Change{{Op: OpUnsetValue, Target: target, Path: pointer, Before: a}}
	}
}

// entries compares two versions of a named list entry by entry. It returns
// false when that is not possible, because the entries that stay changed
// their order or names repeat: then the list is one change.
func entries(target, list, nameField string, before, after any) ([]Change, bool) {
	a, okA := before.([]any)
	b, okB := after.([]any)
	namesA, uniqueA := names(a, nameField)
	namesB, uniqueB := names(b, nameField)
	if (!okA && before != nil) || (!okB && after != nil) || !uniqueA || !uniqueB ||
		(okB && len(b) == 0) || (okA && len(a) == 0) ||
		!slices.Equal(intersect(namesA, namesB), intersect(namesB, namesA)) {
		return nil, false
	}
	var out []Change
	follows := ""
	for i, name := range namesB {
		at := slices.Index(namesA, name)
		if at < 0 || !reflect.DeepEqual(a[at], b[i]) {
			c := Change{Op: OpUpsertEntry, Target: target, Path: joinPointer(list), Name: name, Index: i, Follows: follows, After: b[i]}
			if at >= 0 {
				c.Before = a[at]
			}
			out = append(out, c)
		}
		follows = name
	}
	for i, name := range namesA {
		if !slices.Contains(namesB, name) {
			out = append(out, Change{Op: OpRemoveEntry, Target: target, Path: joinPointer(list), Name: name, Index: i, Before: a[i]})
		}
	}
	return out, true
}

// names lists the names of the entries of a list and reports whether each
// entry has one of its own.
func names(list []any, nameField string) (out []string, unique bool) {
	out = make([]string, len(list))
	unique = true
	for i, v := range list {
		entry, _ := v.(map[string]any)
		out[i], _ = entry[nameField].(string)
		unique = unique && out[i] != "" && !slices.Contains(out[:i], out[i])
	}
	return out, unique
}

// intersect returns the items of a that b holds, in a's order.
func intersect(a, b []string) []string {
	return slices.DeleteFunc(slices.Clone(a), func(v string) bool { return !slices.Contains(b, v) })
}

// union returns the keys of both maps, in order.
func union(a, b map[string]any) []string {
	all := maps.Clone(a)
	if all == nil {
		all = map[string]any{}
	}
	maps.Copy(all, b)
	return sortedKeys(all)
}

// trees compares the node trees of two versions of a document.
type trees struct {
	*differ
	// before and after index the nodes of both versions by identifier.
	before, after map[string]site
}

// sites indexes the nodes of a tree by identifier.
func sites(root site) map[string]site {
	out := map[string]site{}
	eachNode(root, func(s site) bool {
		out[nodeID(s.node)] = s
		return true
	})
	return out
}

// replacement is the change that puts one subtree in place of another.
func replacement(a, b map[string]any) Change {
	return Change{Op: OpReplaceNode, Target: nodeID(a), Node: nodeID(b), Before: a, After: b}
}

// compare returns the changes of a node both trees hold, and of everything
// below it; a and b are its versions. It returns false when the subtree
// cannot be said as single changes that stand alone and nodes also crossed
// its border: then a node further up has to be replaced.
func (t *trees) compare(a, b map[string]any) ([]Change, bool) {
	if nodeID(a) != nodeID(b) {
		return nil, false
	}
	out := t.fields(t.schemas.defs[defNode], nodeID(a), a, b, []string{"children", "slots", "control", "variants"})
	nodes, ok := t.below(a, b)
	switch {
	case ok:
		return append(out, nodes...), true
	case t.closed(a, b):
		return []Change{replacement(a, b)}, true
	}
	return nil, false
}

// below compares what stands below a node.
func (t *trees) below(a, b map[string]any) ([]Change, bool) {
	before, after := below(a), below(b)
	if entangled(before, t.after) || entangled(after, t.before) {
		return nil, false
	}
	var out []Change
	replaced := map[string]bool{}
	keep := t.keepOrder(before, after)
	follows := map[string]string{}
	for _, s := range after {
		id := nodeID(s.node)
		change := Change{Target: nodeID(b), Node: id, Slot: s.slot, Index: s.index, Follows: follows[s.slot]}
		follows[s.slot] = id
		old, existed := t.before[id]
		occupant, fits := t.occupant(before, s)
		switch {
		case !fits:
			return nil, false
		case !existed && occupant != nil:
			out = append(out, replacement(occupant, s.node))
			replaced[nodeID(occupant)] = true
			continue
		case !existed:
			change.Op, change.After = OpInsertNode, s.node
			out = append(out, change)
			continue
		case !keep[id]:
			change.Op = OpMoveNode
			change.Before = map[string]any{"parent": nodeID(old.parent), "slot": old.slot}
			out = append(out, change)
		}
		inner, ok := t.compare(old.node, s.node)
		if !ok {
			return nil, false
		}
		out = append(out, inner...)
	}
	for _, s := range before {
		id := nodeID(s.node)
		if _, stays := t.after[id]; !stays && !replaced[id] {
			out = append(out, Change{Op: OpDeleteNode, Target: id, Before: s.node})
		}
	}
	return out, true
}

// occupant returns the node that stood where s stands, if s is in a slot of
// one node and another node was there. fits is false when s cannot simply
// take the place: the other node moved elsewhere, s itself comes from
// elsewhere, or the slot held a list.
func (t *trees) occupant(before []site, s site) (node map[string]any, fits bool) {
	for _, old := range before {
		if old.slot != s.slot || old.variant != s.variant || s.slot == "" {
			continue
		}
		if (old.index == single) != (s.index == single) {
			return nil, false
		}
		if s.index != single || nodeID(old.node) == nodeID(s.node) {
			return nil, true
		}
		_, stays := t.after[nodeID(old.node)]
		_, existed := t.before[nodeID(s.node)]
		return old.node, !stays && !existed
	}
	return nil, true
}

// entangled reports whether a node that the other tree lacks has one below
// it that the other tree holds: a new node wraps an existing one, or a node
// left a parent that is gone.
func entangled(nodes []site, other map[string]site) bool {
	for _, s := range nodes {
		if _, there := other[nodeID(s.node)]; there {
			continue
		}
		apart := eachNode(s, func(inner site) bool {
			_, there := other[nodeID(inner.node)]
			return !there
		})
		if !apart {
			return true
		}
	}
	return false
}

// closed reports whether the nodes that both trees hold are the same below
// both versions of a node, so that no node crossed its border.
func (t *trees) closed(a, b map[string]any) bool {
	below1, below2 := map[string]bool{}, map[string]bool{}
	collect := func(root map[string]any, other map[string]site, into map[string]bool) {
		eachNode(site{node: root}, func(s site) bool {
			if _, there := other[nodeID(s.node)]; there {
				into[nodeID(s.node)] = true
			}
			return true
		})
	}
	collect(a, t.after, below1)
	collect(b, t.before, below2)
	return maps.Equal(below1, below2)
}

// keepOrder returns the nodes under one parent that keep their place: per
// list, a longest run whose order did not change. The others have moved.
func (t *trees) keepOrder(before, after []site) map[string]bool {
	position := map[string]int{}
	for i, s := range before {
		position[nodeID(s.node)] = i
	}
	bySlot := map[string][]string{}
	for _, s := range after {
		id := nodeID(s.node)
		if old, ok := t.before[id]; ok && nodeID(old.parent) == nodeID(s.parent) && old.slot == s.slot {
			bySlot[s.slot] = append(bySlot[s.slot], id)
		}
	}
	keep := map[string]bool{}
	for _, ids := range bySlot {
		for _, id := range longestIncreasing(ids, position) {
			keep[id] = true
		}
	}
	return keep
}

// longestIncreasing returns a longest subsequence of ids whose positions
// increase.
func longestIncreasing(ids []string, position map[string]int) []string {
	best := make([]int, len(ids))
	prev := make([]int, len(ids))
	end := -1
	for i, id := range ids {
		best[i], prev[i] = 1, -1
		for j := range i {
			if position[ids[j]] < position[id] && best[j]+1 > best[i] {
				best[i], prev[i] = best[j]+1, j
			}
		}
		if end < 0 || best[i] > best[end] {
			end = i
		}
	}
	var out []string
	for i := end; i >= 0; i = prev[i] {
		out = append(out, ids[i])
	}
	return out
}
