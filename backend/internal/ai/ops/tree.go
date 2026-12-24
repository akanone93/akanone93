// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"maps"
	"slices"
)

// site is where a node stands below its parent.
type site struct {
	// parent is the node above; nil for the root of a document.
	parent map[string]any
	// slot is the slot's name; empty for the list of children.
	slot string
	// index is the position in a list; -1 for a slot that holds one node.
	index int
	// variant is true below an experiment's `Variant` node, whose subtrees
	// a person sets up (ABT-001).
	variant bool
	node    map[string]any
}

// below lists the nodes directly under a node, in document order: children,
// then slots by name, then an experiment's subtrees.
func below(node map[string]any) []site {
	var out []site
	children, _ := node["children"].([]any)
	for i, c := range children {
		if n, ok := c.(map[string]any); ok {
			out = append(out, site{parent: node, index: i, node: n})
		}
	}
	slots, _ := node["slots"].(map[string]any)
	for _, name := range sortedKeys(slots) {
		switch fill := slots[name].(type) {
		case map[string]any:
			out = append(out, site{parent: node, slot: name, index: -1, node: fill})
		case []any:
			for i, c := range fill {
				if n, ok := c.(map[string]any); ok {
					out = append(out, site{parent: node, slot: name, index: i, node: n})
				}
			}
		}
	}
	if control, ok := node["control"].(map[string]any); ok {
		out = append(out, site{parent: node, slot: "control", index: -1, variant: true, node: control})
	}
	variants, _ := node["variants"].(map[string]any)
	for _, name := range sortedKeys(variants) {
		if n, ok := variants[name].(map[string]any); ok {
			out = append(out, site{parent: node, slot: name, index: -1, variant: true, node: n})
		}
	}
	return out
}

// eachNode calls f for a node and everything below it, parents first. It
// stops when f returns false.
func eachNode(s site, f func(site) bool) bool {
	if !f(s) {
		return false
	}
	for _, b := range below(s.node) {
		if !eachNode(b, f) {
			return false
		}
	}
	return true
}

// rootSite returns the site of a document's root node; false when the
// document has no node tree.
func rootSite(tree map[string]any) (site, bool) {
	root, ok := tree["root"].(map[string]any)
	return site{index: -1, node: root}, ok
}

// locate finds a node of a document by its identifier.
func locate(tree map[string]any, id string) (site, bool) {
	root, ok := rootSite(tree)
	if !ok {
		return site{}, false
	}
	var at site
	missing := eachNode(root, func(s site) bool {
		if nodeID(s.node) == id {
			at = s
			return false
		}
		return true
	})
	return at, !missing
}

// nodeID returns a node's identifier.
func nodeID(node map[string]any) string {
	id, _ := node["id"].(string)
	return id
}

// detach removes the node at a site from its parent and drops the list or
// slot it leaves empty.
func detach(s site) {
	if s.slot == "" {
		children, _ := s.parent["children"].([]any)
		if children = slices.Delete(slices.Clone(children), s.index, s.index+1); len(children) == 0 {
			delete(s.parent, "children")
			return
		}
		s.parent["children"] = children
		return
	}
	slots, _ := s.parent["slots"].(map[string]any)
	list, isList := slots[s.slot].([]any)
	if isList && len(list) > 1 {
		slots[s.slot] = slices.Delete(slices.Clone(list), s.index, s.index+1)
		return
	}
	delete(slots, s.slot)
	if len(slots) == 0 {
		delete(s.parent, "slots")
	}
}

// put replaces the node at a site.
func put(tree map[string]any, s site, node map[string]any) {
	switch {
	case s.parent == nil:
		tree["root"] = node
	case s.slot == "":
		children, _ := s.parent["children"].([]any)
		children[s.index] = node
	default:
		slots, _ := s.parent["slots"].(map[string]any)
		if list, isList := slots[s.slot].([]any); isList {
			list[s.index] = node
			return
		}
		slots[s.slot] = node
	}
}

// attach inserts a node among a parent's children, or in a slot; list says
// whether the slot takes several nodes. An index beyond the end appends.
func attach(parent map[string]any, slot string, list bool, index int, node map[string]any) {
	if slot == "" {
		children, _ := parent["children"].([]any)
		parent["children"] = insertAt(children, index, node)
		return
	}
	slots, _ := parent["slots"].(map[string]any)
	if slots == nil {
		slots = map[string]any{}
		parent["slots"] = slots
	}
	if !list {
		slots[slot] = node
		return
	}
	nodes, _ := slots[slot].([]any)
	slots[slot] = insertAt(nodes, index, node)
}

// insertAt returns the list with a value at an index; a negative index or
// one beyond the end appends.
func insertAt(list []any, index int, v any) []any {
	if index < 0 || index > len(list) {
		index = len(list)
	}
	return slices.Insert(slices.Clone(list), index, v)
}

// sortedKeys returns the keys of m in order.
func sortedKeys[V any](m map[string]V) []string { return slices.Sorted(maps.Keys(m)) }
