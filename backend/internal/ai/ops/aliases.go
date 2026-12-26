// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
)

// Aliases gives the entities of one conversation short names. A model reads
// and writes `n12` and `@header`, never an identifier: an identifier costs
// many tokens, and one wrong character breaks a reference (ADR-0017). It is
// not safe for concurrent use.
type Aliases struct {
	schemas *Schemas
	// project says which values are sensitive.
	project *Project
	mint    func() (string, error)
	byID    map[string]string
	byAlias map[string]string
	// counts numbers the aliases of each prefix.
	counts map[string]int
}

// NewAliases returns an empty table for a project. mint creates identifiers.
func NewAliases(p *Project, mint func() (string, error)) *Aliases {
	return &Aliases{
		schemas: p.schemas, project: p, mint: mint,
		byID: map[string]string{}, byAlias: map[string]string{}, counts: map[string]int{},
	}
}

// prefixes name what a reference points to by the field it stands in, so
// that an alias tells a reader what it is.
var prefixes = map[string]string{"$t": "t", "$asset": "a", "$graph": "g"}

// Alias returns the alias of an existing entity, giving it one with the
// prefix if it has none.
func (a *Aliases) Alias(prefix, id string) string {
	if alias, ok := a.byID[id]; ok {
		return alias
	}
	a.counts[prefix]++
	alias := fmt.Sprintf("%s%d", prefix, a.counts[prefix])
	a.byID[id], a.byAlias[alias] = alias, id
	return alias
}

// Known returns the identifier an alias stands for.
func (a *Aliases) Known(alias string) (string, bool) {
	id, ok := a.byAlias[alias]
	return id, ok
}

// Show returns a copy of a document in which every identifier is an alias.
// Left out are the fields the server fills and the ones withheld from a
// model; an edit that says the entity again gets those back.
func (a *Aliases) Show(kind schema.DocumentKind, doc map[string]any) map[string]any {
	out, _ := clone(doc).(map[string]any)
	a.show(a.schemas.kinds[kind], out)
	for _, field := range []string{"$schema", "schemaVersion"} {
		delete(out, field)
	}
	return out
}

// ShowEntity returns the document or the part of one that an alias stands
// for in a project, the way Show does, and the document it stands in; nil
// when the project has none.
func (a *Aliases) ShowEntity(p *Project, alias string) (map[string]any, *Document) {
	id, ok := a.byAlias[alias]
	if !ok {
		return nil, nil
	}
	f := p.entity(id)
	if f == nil {
		return nil, nil
	}
	d := p.docs[p.index[id]]
	if d.ID() == id {
		return a.Show(d.Place.Kind, d.Tree), d
	}
	out, _ := clone(f.obj).(map[string]any)
	a.show(f.shape, out)
	return out, d
}

// ShowNode returns a copy of a subtree in which every identifier is an alias.
func (a *Aliases) ShowNode(node map[string]any) map[string]any {
	out, _ := clone(node).(map[string]any)
	a.show(a.schemas.defs[defNode], out)
	return out
}

// show replaces the identifiers of a value in place.
func (a *Aliases) show(n *shape, value any) {
	w := walker{schemas: a.schemas, object: func(n *shape, obj map[string]any) {
		for _, field := range a.project.withheld(n, obj) {
			delete(obj, field)
		}
		if n.def == defComponentRef {
			delete(obj, "version") // the editor fills the current one
		}
	}, id: func(p place) {
		id, ok := p.value.(string)
		if !ok {
			return
		}
		prefix, special := prefixes[p.field]
		if !special {
			prefix = "n"
		}
		p.set(a.Alias(prefix, id))
	}}
	w.walk(n, value)
}

// resolve replaces the aliases of a value the model wrote by identifiers, in
// place, and mints one for every new entity. It returns what it could not
// resolve.
func (a *Aliases) resolve(n *shape, value any) ([]string, error) {
	var problems []string
	var failure error
	w := walker{schemas: a.schemas, id: func(p place) {
		if failure != nil {
			return
		}
		id, problem, err := a.identifier(p)
		switch {
		case err != nil:
			failure = err
		case problem != "":
			problems = append(problems, problem)
		default:
			p.set(id)
		}
	}}
	w.walk(n, value)
	return problems, failure
}

// identifier resolves what stands at one place.
func (a *Aliases) identifier(p place) (id, problem string, err error) {
	if p.owner != nil && p.value == nil {
		id, err = a.mint()
		return id, "", err
	}
	alias, isString := p.value.(string)
	if !isString {
		return "", fmt.Sprintf("%s must be an alias, not %v", fieldName(p.field), p.value), nil
	}
	name, isNew := strings.CutPrefix(alias, "@")
	if !isNew {
		if id, ok := a.byAlias[alias]; ok {
			return id, "", nil
		}
		if _, err := uuid7.Parse(alias); err == nil && a.byID[alias] != "" {
			return alias, "", nil
		}
		return "", fmt.Sprintf("%s: there is no %q; use the alias of an existing entity, or @name for one you create", fieldName(p.field), alias), nil
	}
	if name == "" {
		return "", "an alias needs a name after the @", nil
	}
	id, err = a.reserve(alias)
	return id, "", err
}

// reserve returns the identifier of a new alias, minting it at its first
// use: a reference may come before the entity it names.
func (a *Aliases) reserve(alias string) (string, error) {
	if id, ok := a.byAlias[alias]; ok {
		return id, nil
	}
	id, err := a.mint()
	if err != nil {
		return "", err
	}
	a.byAlias[alias], a.byID[id] = id, alias
	return id, nil
}

// uuids matches identifiers inside a text.
var uuids = regexp.MustCompile(`[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}`)

// Describe replaces the identifiers in a message, such as a diagnostic, by
// aliases, so that the model can act on it.
func (a *Aliases) Describe(text string) string {
	return uuids.ReplaceAllStringFunc(text, func(id string) string { return a.Alias("n", id) })
}

// Spot is where a diagnostic points, in the model's words.
type Spot struct {
	// Alias is the nearest entity around the place; empty when the file is
	// no document of the project.
	Alias string
	// Path is the rest of the way, as a JSON Pointer inside the entity.
	Path string
	// Type is the widget type of the entity, when it is one, and Action the
	// action of the step the place is in.
	Type, Action string
}

// Locate finds the entity a place of a document belongs to: a diagnostic
// says /root/children/3/props/title, a model knows n12.
func (a *Aliases) Locate(p *Project, file, pointer string) Spot {
	d := p.docs[file]
	if d == nil {
		return Spot{Path: pointer}
	}
	spot := Spot{Alias: a.Alias("n", d.ID()), Path: pointer}
	var at any = d.Tree
	rest := pointer
	for rest != "" {
		var step string
		step, rest, _ = strings.Cut(strings.TrimPrefix(rest, "/"), "/")
		if rest != "" {
			rest = "/" + rest
		}
		at = member(at, step)
		obj, _ := at.(map[string]any)
		id, _ := obj["id"].(string)
		if action, _ := obj["action"].(string); action != "" {
			spot.Action = action
		}
		if p.index[id] == file {
			spot = Spot{Alias: a.Alias("n", id), Path: rest}
			if typ, _ := obj["type"].(string); typ != "" {
				if _, known := registry.LookupWidget(typ); known {
					spot.Type = typ
				}
			}
		}
	}
	return spot
}

// member returns what a step of a JSON Pointer leads to; nil for nothing.
func member(at any, step string) any {
	switch v := at.(type) {
	case map[string]any:
		return v[unescape(step)]
	case []any:
		if i, err := strconv.Atoi(step); err == nil && i >= 0 && i < len(v) {
			return v[i]
		}
	}
	return nil
}

// fieldName words a place for a message.
func fieldName(field string) string {
	if field == "" {
		return "an entry"
	}
	return field
}

// clone copies a JSON tree.
func clone(v any) any {
	switch t := v.(type) {
	case map[string]any:
		out := make(map[string]any, len(t))
		for k, item := range t {
			out[k] = clone(item)
		}
		return out
	case []any:
		out := make([]any, len(t))
		for i, item := range t {
			out[i] = clone(item)
		}
		return out
	}
	return v
}
