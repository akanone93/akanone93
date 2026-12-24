// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"fmt"
	"regexp"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema"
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
