// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"fmt"
	"maps"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Document is one parsed document of a project.
type Document struct {
	// Path is where the document stands in the Git layout.
	Path string
	// Place is what the path holds.
	Place schema.Place
	// Tree is the document. Its owner may change it.
	Tree map[string]any
	// entities are the identifiers that stand in it, as indexed last.
	entities []string
}

// ID returns the document's identifier.
func (d *Document) ID() string {
	id, _ := d.Tree["id"].(string)
	return id
}

// Project is the documents of an app's draft a request works on, by path.
// It is not safe for concurrent use.
type Project struct {
	schemas *Schemas
	docs    map[string]*Document
	// depth bounds the nesting of a document.
	depth int
	// index holds the path of the document each entity stands in.
	index map[string]string
	// touched is the document an operation reached last.
	touched *Document
	// guarded are the names of the types that hold sensitive fields.
	guarded map[string]bool
}

// NewProject parses the documents a proposal can touch or refer to: the app,
// the plugins with their pages, components and action graphs, and the
// components of the app. Other files are ignored.
func NewProject(schemas *Schemas, files map[string][]byte, lim limits.Set) (*Project, error) {
	p := &Project{schemas: schemas, docs: map[string]*Document{}, depth: int(lim.Get(limits.DocumentJSONDepth)), index: map[string]string{}}
	for _, file := range slices.Sorted(maps.Keys(files)) {
		place, ok := schema.PlaceOf(file)
		if !ok || schemas.kinds[place.Kind] == nil {
			continue
		}
		data, err := jcs.Canonicalize(files[file], p.depth) // so that 1.0 and 1 do not differ
		if err != nil {
			return nil, fmt.Errorf("ops.NewProject: %s: %w", file, err)
		}
		tree, err := jcs.Parse(data, p.depth)
		if err != nil {
			return nil, fmt.Errorf("ops.NewProject: %s: %w", file, err)
		}
		doc, ok := tree.(map[string]any)
		if !ok {
			return nil, fmt.Errorf("ops.NewProject: %s is not an object", file)
		}
		p.docs[file] = &Document{Path: file, Place: place, Tree: doc}
		p.touched = p.docs[file]
		p.reindex()
	}
	p.guarded = p.guardedTypes()
	return p, nil
}

// reindex records where the entities of the document touched last stand.
func (p *Project) reindex() {
	d := p.touched
	if d == nil {
		return
	}
	p.touched = nil
	for _, id := range d.entities {
		delete(p.index, id)
	}
	d.entities = p.schemas.entities(p.schemas.kinds[d.Place.Kind], d.Tree)
	for _, id := range d.entities {
		p.index[id] = d.Path
	}
}

// indexAnew records where every entity stands.
func (p *Project) indexAnew() {
	clear(p.index)
	for _, d := range p.docs {
		d.entities, p.touched = nil, d
		p.reindex()
	}
}

// Clone returns a copy that shares nothing with p.
func (p *Project) Clone() *Project {
	out := &Project{schemas: p.schemas, docs: make(map[string]*Document, len(p.docs)), depth: p.depth, index: maps.Clone(p.index), guarded: p.guarded}
	for file, d := range p.docs {
		tree, _ := clone(d.Tree).(map[string]any)
		out.docs[file] = &Document{Path: d.Path, Place: d.Place, Tree: tree, entities: d.entities}
	}
	return out
}

// Paths returns the paths of the documents, in order.
func (p *Project) Paths() []string { return slices.Sorted(maps.Keys(p.docs)) }

// Document returns the document at a path, or nil.
func (p *Project) Document(file string) *Document { return p.docs[file] }

// ByID returns the document with an identifier, or nil.
func (p *Project) ByID(id string) *Document {
	if d := p.docs[p.index[id]]; d != nil && d.ID() == id {
		return d
	}
	return nil
}

// FileOf returns the path of the document an entity stands in; empty when
// there is none.
func (p *Project) FileOf(id string) string { return p.index[id] }

// Changed returns the canonical bytes of the documents that differ from
// base's, and the paths base has and p does not.
func (p *Project) Changed(base *Project) (written map[string][]byte, removed []string, err error) {
	written = map[string][]byte{}
	for _, file := range p.Paths() {
		data, err := jcs.Marshal(p.docs[file].Tree)
		if err != nil {
			return nil, nil, fmt.Errorf("ops: %s: %w", file, err)
		}
		if old := base.docs[file]; old != nil {
			before, err := jcs.Marshal(old.Tree)
			if err != nil {
				return nil, nil, fmt.Errorf("ops: %s: %w", file, err)
			}
			if string(before) == string(data) {
				continue
			}
		}
		written[file] = data
	}
	for _, file := range base.Paths() {
		if p.docs[file] == nil {
			removed = append(removed, file)
		}
	}
	return written, removed, nil
}

// entity finds the object an identifier belongs to: a document, a node, or
// an entry of a list.
func (p *Project) entity(id string) *found {
	d := p.docs[p.index[id]]
	if d == nil {
		return nil
	}
	return p.schemas.find(p.schemas.kinds[d.Place.Kind], d.Tree, id)
}

// found is an entity inside a document with its shape.
type found struct {
	obj   map[string]any
	shape *shape
}

// find searches a value for the entity with an identifier.
func (s *Schemas) find(n *shape, value any, id string) *found {
	n = s.choose(n, value)
	if n == nil {
		return nil
	}
	switch v := value.(type) {
	case map[string]any:
		if own, _ := v["id"].(string); own == id && n.owns() {
			return &found{obj: v, shape: n}
		}
		for _, key := range sortedKeys(v) {
			if prop := n.field(key); prop != nil && !s.isID(prop) {
				if f := s.find(prop, v[key], id); f != nil {
					return f
				}
			}
		}
	case []any:
		for _, item := range v {
			if f := s.find(n.Items, item, id); f != nil {
				return f
			}
		}
	}
	return nil
}
