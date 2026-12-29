// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"regexp"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema"
)

// groups joins changes: a union-find over their positions.
type groups []int

// find returns the first change of a group.
func (g groups) find(i int) int {
	for g[i] != i {
		i = g[i]
	}
	return i
}

// join puts two changes into one group, named by the earlier one.
func (g groups) join(i, j int) {
	a, b := g.find(i), g.find(j)
	g[max(a, b)] = min(a, b)
}

// group finds the changes that need each other: one creates what another
// refers to, by identifier or by name in an expression; a node changes its
// widget together with its properties; nodes swap places. Accepting one
// without the other would leave a broken draft.
func group(changes []Change, base *Project) {
	g := make(groups, len(changes))
	for i := range g {
		g[i] = i
	}
	g.byIdentifier(changes, base)
	g.byName(changes)
	g.byWidget(changes)
	g.bySwap(changes, base)
	for i := range changes {
		changes[i].Group = changes[g.find(i)].ID
	}
}

// byIdentifier joins a change with those that refer to what it creates or
// removes.
func (g groups) byIdentifier(changes []Change, base *Project) {
	inBase := map[string]bool{}
	for _, file := range base.Paths() {
		eachObject(base.docs[file].Tree, func(obj map[string]any) { inBase[entityID(obj)] = true })
	}
	creates := map[string]int{}
	for i, c := range changes {
		eachObject(c.After, func(obj map[string]any) {
			if id := entityID(obj); id != "" && !inBase[id] {
				creates[id] = i
			}
		})
	}
	for i, c := range changes {
		eachString(c.After, func(s string) {
			if j, ok := creates[s]; ok {
				g.join(i, j)
			}
		})
		if j, ok := creates[c.Target]; ok {
			g.join(i, j)
		}
	}
}

// entityID returns the identifier an object carries, or nothing.
func entityID(obj map[string]any) string {
	id, _ := obj["id"].(string)
	return id
}

// byName joins a new or removed entry with the expressions that name it.
// Names of a page, a component or a graph are visible in its document, those
// of a plugin or the app in more.
func (g groups) byName(changes []Change) {
	for i, c := range changes {
		added := c.Op == OpUpsertEntry && c.Before == nil
		if !added && c.Op != OpRemoveEntry {
			continue
		}
		named := regexp.MustCompile(`\b` + regexp.QuoteMeta(c.Name) + `\b`)
		for j, other := range changes {
			if i == j || !sees(other.File, c.File) {
				continue
			}
			uses := other.After
			if !added {
				uses = other.Before
			}
			if mentions(uses, named) {
				g.join(i, j)
			}
		}
	}
}

// sees reports whether names declared in one document are visible in
// another: a page's in the page, a plugin's in the plugin, the app's
// everywhere.
func sees(user, declaring string) bool {
	place, _ := schema.PlaceOf(declaring)
	switch place.Kind {
	case schema.KindApp:
		return true
	case schema.KindPlugin:
		return strings.HasPrefix(user, "plugins/"+place.Plugin+"/")
	default:
		return user == declaring
	}
}

// mentions reports whether an expression inside a value, or a value that is
// a name, matches.
func mentions(v any, named *regexp.Regexp) bool {
	found := false
	eachObject(v, func(obj map[string]any) {
		for _, item := range obj {
			if s, ok := item.(string); ok && named.MatchString(s) {
				found = true
			}
		}
	})
	return found
}

// byWidget joins the changes of a node whose widget or component changes:
// its properties, events and slots belong to the new one.
func (g groups) byWidget(changes []Change) {
	of := map[string]int{}
	for i, c := range changes {
		if c.Path == "/type" || c.Path == "/component" {
			if j, ok := of[c.Target]; ok {
				g.join(i, j)
			}
			of[c.Target] = i
		}
	}
	for i, c := range changes {
		if j, ok := of[c.Target]; ok {
			g.join(i, j)
		}
	}
}

// bySwap joins a move into a place that only another move makes possible:
// the new parent stood below the node.
func (g groups) bySwap(changes []Change, base *Project) {
	moves := map[string]int{}
	for i, c := range changes {
		if c.Op == OpMoveNode {
			moves[c.Node] = i
		}
	}
	for i, c := range changes {
		if c.Op != OpMoveNode {
			continue
		}
		for _, above := range ancestors(base, c.File, c.Target, c.Node) {
			if j, ok := moves[above]; ok {
				g.join(i, j)
			}
		}
	}
}

// ancestors lists the nodes from one up to another above it, without the
// upper one; nothing when it is not above.
func ancestors(p *Project, file, from, to string) []string {
	d := p.docs[file]
	if d == nil {
		return nil
	}
	var path []string
	for id := from; id != ""; {
		if id == to {
			return path
		}
		path = append(path, id)
		at, ok := locate(d.Tree, id)
		if !ok || slices.Contains(path[:len(path)-1], id) {
			return nil
		}
		id = nodeID(at.parent)
	}
	return nil
}
