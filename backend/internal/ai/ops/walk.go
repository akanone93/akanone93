// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io/fs"
	"maps"
	"path"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema"
)

// Names of shared definitions the walk treats apart.
const (
	defID           = "id"
	defComponentRef = "componentRef"
	defNode         = "node"
	defStep         = "step"
)

// owners are the definitions whose field `id` is the entity's own
// identifier. Everywhere else an identifier refers to an entity.
var owners = []string{"param", "stateEntry", "dataSource", "collection", defNode, "form", "timeline"}

// shape is the part of a JSON Schema the walk follows.
type shape struct {
	Ref                  string            `json:"$ref"`
	Type                 json.RawMessage   `json:"type"`
	Properties           map[string]*shape `json:"properties"`
	Required             []string          `json:"required"`
	Items                *shape            `json:"items"`
	AdditionalProperties json.RawMessage   `json:"additionalProperties"`
	OneOf                []*shape          `json:"oneOf"`
	AnyOf                []*shape          `json:"anyOf"`

	// def is the name of the shared definition this is, or a document's
	// kind; empty for an inline shape.
	def string
	// values is the shape of the values of an object with free keys.
	values *shape
}

// Schemas knows where identifiers stand in every kind of document. It is
// immutable and safe for concurrent use.
type Schemas struct {
	defs  map[string]*shape
	kinds map[schema.DocumentKind]*shape
}

// free is the shape of a value the schema leaves open, such as the settings
// of a data source: anything may stand in it, and no identifiers do.
var free = func() *shape {
	n := &shape{}
	n.values, n.Items = n, n
	return n
}()

// kindFiles names the schema of each kind of document a proposal can touch.
var kindFiles = map[schema.DocumentKind]string{
	schema.KindPage:        "page.schema.json",
	schema.KindActionGraph: "action-graph.schema.json",
	schema.KindComponent:   "component.schema.json",
	schema.KindPlugin:      "plugin.schema.json",
	schema.KindApp:         "app.schema.json",
}

// NewSchemas reads the embedded JSON Schemas.
func NewSchemas() (*Schemas, error) {
	files := schema.JSONSchemas()
	var common struct {
		Defs map[string]*shape `json:"$defs"`
	}
	if err := readShape(files, "common.schema.json", &common); err != nil {
		return nil, err
	}
	s := &Schemas{defs: common.Defs, kinds: map[schema.DocumentKind]*shape{}}
	for name, def := range s.defs {
		def.def = name
		if err := def.prepare(); err != nil {
			return nil, fmt.Errorf("ops.NewSchemas: %s: %w", name, err)
		}
	}
	for kind, file := range kindFiles {
		doc := &shape{}
		if err := readShape(files, file, doc); err != nil {
			return nil, err
		}
		doc.def = string(kind)
		if err := doc.prepare(); err != nil {
			return nil, fmt.Errorf("ops.NewSchemas: %s: %w", file, err)
		}
		s.kinds[kind] = doc
	}
	return s, nil
}

// readShape decodes one embedded schema.
func readShape(files fs.FS, name string, into any) error {
	data, err := fs.ReadFile(files, name)
	if err != nil {
		return fmt.Errorf("ops: read %s: %w", name, err)
	}
	if err := json.Unmarshal(data, into); err != nil {
		return fmt.Errorf("ops: decode %s: %w", name, err)
	}
	return nil
}

// prepare decodes the shapes of free-keyed values, throughout.
func (n *shape) prepare() error {
	children := slices.Collect(maps.Values(n.Properties))
	children = append(children, n.OneOf...)
	children = append(children, n.AnyOf...)
	children = append(children, n.Items)
	raw := bytes.TrimSpace(n.AdditionalProperties)
	switch {
	case len(raw) > 0 && raw[0] == '{':
		n.values = &shape{}
		if err := json.Unmarshal(raw, n.values); err != nil {
			return fmt.Errorf("additionalProperties: %w", err)
		}
		children = append(children, n.values)
	case len(n.Properties) == 0 && string(raw) != "false" && n.accepts(map[string]any{}):
		n.values = free
	}
	for _, c := range children {
		if c == nil {
			continue
		}
		if err := c.prepare(); err != nil {
			return err
		}
	}
	return nil
}

// resolve follows references to the shared definition.
func (s *Schemas) resolve(n *shape) *shape {
	for n != nil && n.Ref != "" {
		n = s.defs[path.Base(n.Ref)]
	}
	return n
}

// place is one position in a document that holds, or should hold, an
// identifier.
type place struct {
	// owner is the entity whose own identifier this is; nil for a
	// reference. An entity that needs an identifier and has none is
	// visited too.
	owner map[string]any
	// field is the property the identifier stands in, such as `$graph`.
	field string
	// value is what stands there; nil when an entity has no identifier yet.
	value any
	// set replaces it.
	set func(any)
}

// walker visits a value along its schema. Either function may be nil.
type walker struct {
	schemas *Schemas
	// id is called for every identifier.
	id func(place)
	// object is called for every object with its shape, before its fields.
	object func(n *shape, obj map[string]any)
}

// walk visits value, which has shape n. Keys are visited in order, so that
// minted identifiers do not depend on map order.
func (w walker) walk(n *shape, value any) {
	n = w.schemas.choose(n, value)
	if n == nil {
		return
	}
	switch v := value.(type) {
	case map[string]any:
		w.walkObject(n, v)
	case []any:
		items := w.schemas.resolve(n.Items)
		if items == nil {
			return
		}
		if items.def == defID {
			for i, item := range v {
				w.visit(place{field: "", value: item, set: func(id any) { v[i] = id }})
			}
			return
		}
		for _, item := range v {
			w.walk(n.Items, item)
		}
	}
}

// walkObject visits the fields of an object.
func (w walker) walkObject(n *shape, obj map[string]any) {
	if w.object != nil {
		w.object(n, obj)
	}
	keys := slices.Sorted(maps.Keys(obj))
	if n.owns() && slices.Contains(n.Required, "id") && !slices.Contains(keys, "id") {
		w.visit(place{owner: obj, field: "id", set: func(id any) { obj["id"] = id }})
	}
	for _, key := range keys {
		prop := n.field(key)
		if prop == nil {
			continue
		}
		if !w.schemas.isID(prop) {
			w.walk(prop, obj[key])
			continue
		}
		p := place{field: key, value: obj[key], set: func(id any) { obj[key] = id }}
		if key == "id" && n.owns() {
			p.owner = obj
		}
		w.visit(p)
	}
}

// visit calls the identifier function, if there is one.
func (w walker) visit(p place) {
	if w.id != nil {
		w.id(p)
	}
}

// owns reports whether the field `id` of the shape is the entity's own.
func (n *shape) owns() bool {
	_, isKind := kindFiles[schema.DocumentKind(n.def)]
	return isKind || slices.Contains(owners, n.def)
}

// isID reports whether a shape is an identifier.
func (s *Schemas) isID(n *shape) bool {
	r := s.resolve(n)
	return r != nil && r.def == defID
}

// choose picks the alternative of a union that fits a value: the only one of
// the value's JSON type, else the one that declares every key of the object,
// else the one with free keys. A shape without alternatives is itself.
func (s *Schemas) choose(n *shape, value any) *shape {
	n = s.resolve(n)
	if n == nil || len(n.Properties) > 0 {
		return n
	}
	alternatives := s.flatten(n, 0)
	if len(alternatives) == 0 {
		return n
	}
	var fits []*shape
	for _, a := range alternatives {
		if a.accepts(value) {
			fits = append(fits, a)
		}
	}
	obj, isObject := value.(map[string]any)
	if len(fits) == 1 || !isObject {
		return first(fits)
	}
	for _, a := range fits {
		if len(a.Properties) > 0 && declaresAll(a, obj) {
			return a
		}
	}
	for _, a := range fits {
		if a.values != nil {
			return a
		}
	}
	return nil
}

// flatten lists the alternatives of a union, following unions inside it.
func (s *Schemas) flatten(n *shape, depth int) []*shape {
	const maxDepth = 4 // the schemas nest unions twice; more is a loop
	var out []*shape
	for _, a := range append(slices.Clone(n.OneOf), n.AnyOf...) {
		r := s.resolve(a)
		if r == nil || (r.Type == nil && len(r.Properties) == 0 && len(r.OneOf)+len(r.AnyOf) == 0) {
			continue // a rule about required fields, not a shape
		}
		if len(r.OneOf)+len(r.AnyOf) > 0 && len(r.Properties) == 0 && depth < maxDepth {
			out = append(out, s.flatten(r, depth+1)...)
			continue
		}
		out = append(out, r)
	}
	return out
}

// accepts reports whether the shape's JSON type can be the value's.
func (n *shape) accepts(value any) bool {
	var want string
	switch value.(type) {
	case map[string]any:
		want = "object"
	case []any:
		want = "array"
	default:
		return false // scalars hold no identifiers below them
	}
	return strings.Contains(string(n.Type), `"`+want+`"`)
}

// declaresAll reports whether the shape declares every key of obj.
func declaresAll(n *shape, obj map[string]any) bool {
	for key := range obj {
		if _, ok := n.Properties[key]; !ok && !strings.HasPrefix(key, "x-") {
			return false
		}
	}
	return true
}

// first returns the first shape, or nil.
func first(shapes []*shape) *shape {
	if len(shapes) == 0 {
		return nil
	}
	return shapes[0]
}

// entities lists the identifiers of the entities a value holds.
func (s *Schemas) entities(n *shape, value any) []string {
	var out []string
	walker{schemas: s, id: func(p place) {
		if id, ok := p.value.(string); ok && p.owner != nil {
			out = append(out, id)
		}
	}}.walk(n, value)
	return out
}

// child returns the shape of the value below n at one step of a JSON
// Pointer; value is what stands at n. It returns nil where the schema
// declares nothing.
func (s *Schemas) child(n *shape, value any, step string) *shape {
	n = s.choose(n, value)
	if n == nil {
		return nil
	}
	if _, isList := value.([]any); isList {
		return n.Items
	}
	return n.field(step)
}

// field returns the shape of an object's field; nil when the schema declares
// none.
func (n *shape) field(key string) *shape {
	if prop, ok := n.Properties[key]; ok {
		return prop
	}
	return n.values
}
