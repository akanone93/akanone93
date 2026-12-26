// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// scopeKind is a scope of state (STA-001) and the root its entries are read
// under.
type scopeKind string

const (
	scopeApp       scopeKind = "app"
	scopePlugin    scopeKind = "plugin"
	scopePage      scopeKind = "page"
	scopeComponent scopeKind = "component"
	scopeRun       scopeKind = "run"
)

// stateChange is a changed entry of a scope, for a trigger that watches it
// (ACT-002).
type stateChange struct {
	// path is a root and an entry, such as `page.count`.
	path           string
	previous, next pxl.Value
}

// scopeDecl is what a document declares in one scope.
type scopeDecl struct {
	state   []*stateModel
	forms   []*formModel
	sources []*sourceModel
}

// scopeState holds the values of one scope: of the app, a plugin, a page or
// component that is open, or an action run. Writes are checked against the
// declared type (STA-002), and a computed entry is evaluated again when
// something it reads changed, and only then (STA-004), here and in the
// scopes inside this one.
//
// It has no lock: a session is used by one goroutine at a time.
type scopeState struct {
	kind scopeKind
	decl scopeDecl
	// env is what the scope's own expressions see, itself included.
	env evalEnv
	// values is replaced on every write and never changed, so an expression
	// may keep what it read.
	values pxl.Map
	// data are the data sources of the scope by name, the `data` root.
	data pxl.Map
	// reads is what each computed entry read when it was last evaluated.
	reads map[string][]pxl.Value
	// derived names the entries, and `form.field` the fields, that hold a
	// value computed from a sensitive one.
	derived map[string]bool
	changes []stateChange
	// loads names the data sources that setData was called for, for the
	// triggers of ACT-002.
	loads []string
	outer *scopeState
	inner []*scopeState
}

// openScope starts a scope inside those env sees. saved holds the values of
// a snapshot, nil for none; an entry it does not name has its default.
func openScope(kind scopeKind, decl scopeDecl, env evalEnv, saved *savedScope) (*scopeState, error) {
	s := &scopeState{kind: kind, decl: decl, reads: map[string][]pxl.Value{}, derived: map[string]bool{}, data: pxl.Map{}}
	for _, o := range []*scopeState{env.run, env.component, env.page, env.plugin, env.app} {
		if o != nil {
			s.outer = o
			o.inner = append(o.inner, s)
			break
		}
	}
	s.setEnv(env)
	for _, src := range decl.sources {
		s.data[src.name] = pxl.Map{"value": nil, "loading": false, "error": nil, "hasMore": false, "status": "ready"}
	}
	values := pxl.Map{}
	for _, d := range decl.state {
		if d.computed == nil {
			values[d.name] = s.defaultOf(d.name, d.def)
		}
	}
	for _, f := range decl.forms {
		values[f.name] = s.newForm(f)
	}
	s.values = values
	if saved != nil {
		if err := s.load(*saved); err != nil {
			s.close()
			return nil, err
		}
	}
	s.compute()
	s.changes = nil
	return s, nil
}

// setEnv changes what the scope's expressions see, for a component whose
// props changed.
func (s *scopeState) setEnv(env evalEnv) {
	env.unlocalised = true
	switch s.kind {
	case scopeApp:
		env.app = s
	case scopePlugin:
		env.plugin = s
	case scopePage:
		env.page = s
	case scopeComponent:
		env.component = s
	case scopeRun:
		env.run = s
	}
	s.env = env
}

// view is what the documents inside the scope see.
func (s *scopeState) view() evalEnv {
	e := s.env
	e.unlocalised = false
	return e
}

// close ends the scope; the scopes around it stop telling it of changes.
func (s *scopeState) close() {
	if s.outer != nil {
		s.outer.inner = slices.DeleteFunc(s.outer.inner, func(x *scopeState) bool { return x == s })
	}
}

// defaultOf gives a default. It is a constant, so nothing is in sight.
func (s *scopeState) defaultOf(name string, v *valueModel) pxl.Value {
	if v.isLiteral() {
		return v.value()
	}
	out, err := eval(v, evalEnv{owner: s.env.owner})
	if err != nil {
		s.env.session.report(plxerr.Wrap(plxerr.PropValueInvalid, err, "the default of %s.%s", s.kind, name))
	}
	return out
}

// entry finds a declared entry.
func (s *scopeState) entry(name string) *stateModel {
	for _, d := range s.decl.state {
		if d.name == name {
			return d
		}
	}
	return nil
}

func (s *scopeState) form(name string) *formModel {
	for _, f := range s.decl.forms {
		if f.name == name {
			return f
		}
	}
	return nil
}

// takeChanges returns what changed since the last call, in order.
func (s *scopeState) takeChanges() []stateChange {
	out := s.changes
	s.changes = nil
	return out
}

// set replaces an entry and lets everything that reads it follow.
func (s *scopeState) set(name string, v pxl.Value) {
	s.put(name, v)
	s.refresh()
}

func (s *scopeState) put(name string, v pxl.Value) {
	was := s.values[name]
	if _, known := s.values[name]; known && sameValue(was, v) {
		return
	}
	next := maps.Clone(s.values)
	next[name] = v
	s.values = next
	s.changes = append(s.changes, stateChange{path: string(s.kind) + "." + name, previous: was, next: v})
}

// refresh evaluates again the computed entries whose reads changed, here
// and in the scopes inside.
func (s *scopeState) refresh() {
	s.compute()
	for _, in := range s.inner {
		in.refresh()
	}
}

func (s *scopeState) compute() {
	for _, d := range s.decl.state {
		if d.computed == nil {
			continue
		}
		reads := make([]pxl.Value, len(d.computed.reads))
		for i, r := range d.computed.reads {
			// The clock is no reason to compute again, as on a device.
			if r[0] != pxl.NowRoot {
				reads[i] = s.env.read(r)
			}
		}
		if was, done := s.reads[d.name]; done && sameValue(pxl.List(was), pxl.List(reads)) {
			continue
		}
		s.reads[d.name] = reads
		v, err := evalProgram(d.computed, s.env)
		if err != nil {
			s.env.session.report(plxerr.Wrap(plxerr.PropValueInvalid, err, "computed state %s.%s", s.kind, d.name))
		}
		s.derived[d.name] = s.env.programReadsSensitive(d.computed)
		s.put(d.name, v)
	}
}

// setData replaces what the `data` root says of a source.
func (s *scopeState) setData(source string, v pxl.Map) {
	next := maps.Clone(s.data)
	next[source] = v
	s.data = next
	s.loads = append(s.loads, source)
	s.refresh()
}

// writable finds an entry that may be written.
func (s *scopeState) writable(name string) (*stateModel, error) {
	d := s.entry(name)
	if d == nil {
		return nil, plxerr.New(plxerr.StateWriteRefused, "the %s state has no entry %s", s.kind, name)
	}
	if d.computed != nil {
		return nil, plxerr.New(plxerr.StateWriteRefused, "state %s is computed, so it cannot be written", name)
	}
	return d, nil
}

// write sets an entry (setState). sensitive says that the value was computed
// from a sensitive one: it is then kept out of snapshots as well.
func (s *scopeState) write(name string, v pxl.Value, sensitive bool) error {
	d, err := s.writable(name)
	if err != nil {
		return err
	}
	typed, ok := conform(d.typ, v)
	if !ok {
		return errMismatch("state "+name, d.typ)
	}
	s.derived[name] = sensitive
	s.set(name, typed)
	return nil
}

// patch merges fields into an object (patchState).
func (s *scopeState) patch(name string, fields pxl.Map, sensitive bool) error {
	if _, err := s.writable(name); err != nil {
		return err
	}
	current, ok := s.values[name].(pxl.Map)
	if !ok {
		return plxerr.New(plxerr.StateWriteRefused, "state %s is not an object to patch", name)
	}
	merged := maps.Clone(current)
	maps.Copy(merged, fields)
	return s.write(name, merged, sensitive || s.derived[name])
}

// reset gives an entry its default again (resetState).
func (s *scopeState) reset(name string) error {
	d, err := s.writable(name)
	if err != nil {
		return err
	}
	delete(s.derived, name)
	s.set(name, s.defaultOf(name, d.def))
	return nil
}

// sensitivePath says whether what is at a path under the scope is, or was
// computed from, a sensitive value. No path means the whole scope.
func (s *scopeState) sensitivePath(path []string) bool {
	if len(path) == 0 {
		return slices.ContainsFunc(s.decl.state, func(d *stateModel) bool { return s.sensitivePath([]string{d.name}) }) ||
			slices.ContainsFunc(s.decl.forms, func(f *formModel) bool { return s.sensitivePath([]string{f.name}) })
	}
	if f := s.form(path[0]); f != nil {
		if len(path) > 1 && path[1] != "values" {
			return false
		}
		return slices.ContainsFunc(f.fields, func(x *fieldModel) bool {
			return (len(path) < 3 || path[2] == x.name) && (x.sensitive || s.derived[f.name+"."+x.name])
		})
	}
	d := s.entry(path[0])
	return d != nil && (d.sensitive || s.derived[d.name])
}

// write sets what is at a state path: an entry (`page.count`), a field of a
// form (`page.form.values.name`), its touched mark or all its values.
func (e evalEnv) write(path string, v pxl.Value, sensitive bool) error {
	s, name, err := e.target(path)
	if err != nil {
		return err
	}
	parts := strings.Split(name, ".")
	if f := s.form(parts[0]); f != nil {
		return s.writeForm(f, parts[1:], v, sensitive)
	}
	return s.write(name, v, sensitive)
}

// patch merges fields into the object at a state path.
func (e evalEnv) patch(path string, fields pxl.Map, sensitive bool) error {
	s, name, err := e.target(path)
	if err != nil {
		return err
	}
	return s.patch(name, fields, sensitive)
}

// reset gives the entry at a state path its default again.
func (e evalEnv) reset(path string) error {
	s, name, err := e.target(path)
	if err != nil {
		return err
	}
	return s.reset(name)
}

func (e evalEnv) target(path string) (*scopeState, string, error) {
	root, name, ok := strings.Cut(path, ".")
	if !ok || root == "" {
		return nil, "", plxerr.New(plxerr.StateWriteRefused, "%s is not a state path", path)
	}
	s := e.scope(root)
	if s == nil {
		return nil, "", plxerr.New(plxerr.StateWriteRefused, "no %s state is in scope here", root)
	}
	return s, name, nil
}

// errMismatch says that a value does not have its type. It never shows the
// value: whether it is personal is not known here.
func errMismatch(what string, t *pxl.Type) error {
	return plxerr.New(plxerr.StateWriteTypeMismatch, "%s is a %s; the value is not", what, t) //nolint:wrapcheck // A new Plux error.
}

// conform gives v as a value of type t, or false when it is none. A nil type
// accepts everything.
func conform(t *pxl.Type, v pxl.Value) (pxl.Value, bool) {
	if t == nil {
		return v, true
	}
	if _, id := v.(int64); id && t.Kind() == pxl.KindEnum {
		return v, true // The permanent ID of a registry enum's value.
	}
	out, err := pxl.FromJSON(t, jsonOf(v))
	return out, err == nil
}

// jsonOf is the JSON form of a value whose type is not known. A double keeps
// a fraction, so that 3.0 is no int, as on a device.
func jsonOf(v pxl.Value) any {
	switch x := v.(type) {
	case float64:
		n, _ := pxl.ToJSON(nil, x).(json.Number)
		if !strings.ContainsAny(n.String(), ".e") {
			n += ".0"
		}
		return n
	case pxl.List:
		out := make([]any, len(x))
		for i, e := range x {
			out[i] = jsonOf(e)
		}
		return out
	case pxl.Map:
		out := make(map[string]any, len(x))
		for k, e := range x {
			out[k] = jsonOf(e)
		}
		return out
	default:
		return pxl.ToJSON(nil, v)
	}
}

// The parts of a form's state (STA-020, ADR-0047).
const (
	formValues  = "values"
	formErrors  = "errors"
	formDirty   = "dirty"
	formTouched = "touched"
	formStatus  = "status"
	formValid   = "valid"
	formIdle    = "idle"
)

// newForm is a form nobody has filled in.
func (s *scopeState) newForm(f *formModel) pxl.Map {
	values, clean, none := pxl.Map{}, pxl.Map{}, pxl.Map{}
	for _, x := range f.fields {
		values[x.name] = s.defaultOf(f.name+"."+x.name, x.initial)
		clean[x.name], none[x.name] = false, nil
	}
	return s.judged(f, pxl.Map{
		formValues: values, formErrors: none, formDirty: clean, formTouched: clean, formStatus: formIdle, "validating": false,
	})
}

// judged sets a form's errors and whether it is valid. The session's
// validators say so; without them a form with rules is not valid, so that
// nothing unchecked is ever submitted.
func (s *scopeState) judged(f *formModel, state pxl.Map) pxl.Map {
	if check := s.env.session.validate; check != nil {
		return check(s.view(), f, state)
	}
	state[formValid] = !slices.ContainsFunc(f.fields, func(x *fieldModel) bool { return len(x.validators) > 0 })
	return state
}

// setForm replaces parts of a form's state and judges it again.
func (s *scopeState) setForm(f *formModel, parts pxl.Map) {
	current, _ := s.values[f.name].(pxl.Map)
	next := maps.Clone(current)
	maps.Copy(next, parts)
	s.set(f.name, s.judged(f, next))
}

// formPart returns a copy of one part of a form's state.
func (s *scopeState) formPart(f *formModel, part string) pxl.Map {
	state, _ := s.values[f.name].(pxl.Map)
	fields, _ := state[part].(pxl.Map)
	return maps.Clone(fields)
}

// writeForm sets a field's value or touched mark, or every value at once.
func (s *scopeState) writeForm(f *formModel, path []string, v pxl.Value, sensitive bool) error {
	if len(path) == 1 && path[0] == formValues {
		all, ok := v.(pxl.Map)
		if !ok {
			return plxerr.New(plxerr.StateWriteTypeMismatch, "form state %s.values is an object of the form's fields", f.name)
		}
		return s.writeFields(f, all, sensitive)
	}
	var x *fieldModel
	if len(path) == 2 {
		x = f.field(path[1])
	}
	switch {
	case x != nil && path[0] == formValues:
		return s.writeFields(f, pxl.Map{x.name: v}, sensitive)
	case x != nil && path[0] == formTouched:
		touched, ok := v.(bool)
		if !ok {
			return plxerr.New(plxerr.StateWriteTypeMismatch, "form state %s.touched.%s is a bool", f.name, x.name)
		}
		marks := s.formPart(f, formTouched)
		marks[x.name] = touched
		s.setForm(f, pxl.Map{formTouched: marks})
		return nil
	default:
		return plxerr.New(plxerr.StateWriteRefused, "only the values and touched marks of form %s can be written", f.name)
	}
}

// writeFields sets fields after checking all of them, so that a refused
// write changes nothing.
func (s *scopeState) writeFields(f *formModel, given pxl.Map, sensitive bool) error {
	values, dirty := s.formPart(f, formValues), s.formPart(f, formDirty)
	for name, v := range given {
		x := f.field(name)
		if x == nil {
			return plxerr.New(plxerr.StateWriteTypeMismatch, "form %s has no such field", f.name)
		}
		typed, ok := conform(x.typ, v)
		if !ok {
			return errMismatch("form field "+f.name+"."+name, x.typ)
		}
		values[name] = typed
		dirty[name] = !sameValue(typed, s.defaultOf(f.name+"."+name, x.initial))
	}
	for name := range given {
		s.derived[f.name+"."+name] = sensitive
	}
	s.setForm(f, pxl.Map{formValues: values, formDirty: dirty})
	return nil
}

// sortedNames are the names a mark is set for.
func sortedNames(marks pxl.Map) []string {
	var out []string
	for name, set := range marks {
		if set == true {
			out = append(out, name)
		}
	}
	slices.Sort(out)
	return out
}
