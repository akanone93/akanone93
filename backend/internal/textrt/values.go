// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"errors"
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
)

// valueKind says how a value is evaluated.
type valueKind uint8

const (
	// valueLiteral stands for itself, lists and objects of literals too.
	valueLiteral valueKind = iota
	valueBinding
	valueTranslation
	// valueAsset and valueRoute are literals whose text is an asset's ID and
	// a route's name.
	valueAsset
	valueRoute
	valueToken
	valueList
	valueObject
)

// valueModel is a value of a document: a prop, an input, a default.
type valueModel struct {
	kind    valueKind
	literal pxl.Value
	program *program
	// name is the translation key's ID, the asset's ID, the route or the
	// path of the design token.
	name  string
	items []*valueModel
	// entries are the fields of an object, the entries of a map or the
	// arguments of a translation. They are kept for a literal too: a widget
	// reads its fields by their permanent IDs.
	entries []entryModel
}

// entryModel is a field or map entry. id is a permanent field ID for the
// value types of the registry.
type entryModel struct {
	id    uint32
	name  string
	value *valueModel
}

// fold makes a list or object of literals a literal, so that it is built
// once for all sessions.
func (v *valueModel) fold() {
	switch v.kind {
	case valueList:
		list := make(pxl.List, len(v.items))
		for i, x := range v.items {
			if !x.isLiteral() {
				return
			}
			list[i] = x.value()
		}
		v.kind, v.literal = valueLiteral, list
	case valueObject:
		obj := make(pxl.Map, len(v.entries))
		for _, e := range v.entries {
			if !e.value.isLiteral() {
				return
			}
			obj[e.name] = e.value.value()
		}
		v.kind, v.literal = valueLiteral, obj
	default:
	}
}

func (v *valueModel) isLiteral() bool {
	return v == nil || v.kind == valueLiteral || v.kind == valueAsset || v.kind == valueRoute
}

// value is a literal's value, null for no value.
func (v *valueModel) value() pxl.Value {
	if v == nil {
		return nil
	}
	return v.literal
}

// program is a PXL program with the paths it reads split into names.
type program struct {
	*pxl.Program
	reads [][]string
}

func newProgram(p *pxl.Program) *program {
	out := &program{Program: p}
	for _, r := range p.Reads {
		out.reads = append(out.reads, strings.Split(r, "."))
	}
	return out
}

// rootValue is a root added to a scope: `params` of a page, `item` and
// `index` of a list's row, `event` and `steps` of a run. A newer one hides
// an older one of the same name.
type rootValue struct {
	name  string
	value pxl.Value
	// sensitive names the fields of the value that are sensitive; the name
	// "" says that all of it is.
	sensitive map[string]bool
	// alias is set for the root of a FormScope: the state of a form, read
	// when an expression runs, so that a run sees what it wrote itself.
	alias *formAlias
	outer *rootValue
}

// formAlias is the form that the root `form` stands for (STA-020).
type formAlias struct {
	scope *scopeState
	form  string
}

// evalEnv is what an expression sees at one place: the roots of
// spec Appendix E.2. It is a small value, copied and extended with `with`
// for a component, a row or a run; the scopes it points to are the session's
// own.
type evalEnv struct {
	session *Session
	// owner is the bundle the expression is written in: its messages come
	// before the app's.
	owner *ownerModel
	// The scopes in sight; nil where there is none.
	app, plugin, page, component, run *scopeState
	extra                             *rootValue
	// unlocalised leaves out the locale: a computed entry or a default sees
	// none on a device either, so that a value never depends on the language
	// it was computed in.
	unlocalised bool
}

// with adds a root.
func (e evalEnv) with(name string, v pxl.Value) evalEnv {
	return e.withSensitive(name, v, nil)
}

// withSensitive adds a root with sensitive fields.
func (e evalEnv) withSensitive(name string, v pxl.Value, fields map[string]bool) evalEnv {
	e.extra = &rootValue{name: name, value: v, sensitive: fields, outer: e.extra}
	return e
}

// withForm adds the root `form` of a FormScope: the form of the component,
// else of the page, with that name.
func (e evalEnv) withForm(name string) evalEnv {
	for _, s := range []*scopeState{e.component, e.page} {
		if s != nil && s.form(name) != nil {
			e.extra = &rootValue{name: "form", alias: &formAlias{scope: s, form: name}, outer: e.extra}
			return e
		}
	}
	return e
}

func (e evalEnv) added(name string) *rootValue {
	for r := e.extra; r != nil; r = r.outer {
		if r.name == name {
			return r
		}
	}
	return nil
}

// scope returns the state scope a root names, or nil.
func (e evalEnv) scope(root string) *scopeState {
	switch root {
	case "app":
		return e.app
	case "plugin":
		return e.plugin
	case "page":
		return e.page
	case "component":
		return e.component
	case "run":
		return e.run
	default:
		return nil
	}
}

// root returns the value of a root, or false when it is not in sight.
func (e evalEnv) root(name string) (pxl.Value, bool) {
	if r := e.added(name); r != nil {
		if r.alias != nil {
			return r.alias.scope.values[r.alias.form], true
		}
		return r.value, true
	}
	if s := e.scope(name); s != nil {
		return s.values, true
	}
	if e.session == nil {
		return nil, false
	}
	switch name {
	case "user":
		return e.session.user, true
	case "flags":
		return e.session.flags, true
	case "experiment":
		return e.session.experiments, true
	case "env":
		return e.session.rel.app.env, true
	case "device":
		return e.session.device(), true
	case "data":
		return e.dataRoot(), true
	case pxl.NowRoot:
		now := e.session.host.Now()
		_, offset := now.Zone()
		const secondsPerMinute = 60
		return pxl.DateTime{Millis: now.UnixMilli(), Offset: int32(offset / secondsPerMinute)}, true //nolint:gosec // An offset is less than a day.
	default:
		return nil, false
	}
}

// read returns the value at a path such as `page.draft.title`, null when
// there is none.
func (e evalEnv) read(path []string) pxl.Value {
	v, _ := e.root(path[0])
	return valueAt(v, path[1:])
}

// valueAt walks objects and maps.
func valueAt(v pxl.Value, path []string) pxl.Value {
	for _, k := range path {
		m, ok := v.(pxl.Map)
		if !ok {
			return nil
		}
		v = m[k]
	}
	return v
}

// evalProgram runs a program with the roots it reads and no others. The
// error says what kind of problem it was, never a value.
func evalProgram(p *program, e evalEnv) (pxl.Value, error) {
	inputs := make(map[string]pxl.Value, len(p.reads))
	for _, r := range p.reads {
		if _, done := inputs[r[0]]; done {
			continue
		}
		if v, ok := e.root(r[0]); ok {
			inputs[r[0]] = v
		}
	}
	var loc *pxl.LocaleContext
	if !e.unlocalised && e.session != nil {
		loc = e.session.localeContext(e.owner)
	}
	v, err := p.EvalIn(inputs, e.owner.limits, loc)
	if err == nil {
		return v, nil
	}
	reason := "it failed"
	var failed *pxl.EvalError
	if errors.As(err, &failed) {
		reason = failed.Kind.String()
	}
	return nil, plxerr.New(plxerr.PropValueInvalid, "a binding could not be evaluated: %s", reason) //nolint:wrapcheck // A new Plux error.
}

// eval gives the value of v, null for nil. A design token is null: it is a
// colour, a size or a font, and a text has none.
func eval(v *valueModel, e evalEnv) (pxl.Value, error) {
	if v == nil {
		return nil, nil
	}
	switch v.kind {
	case valueBinding:
		return evalProgram(v.program, e)
	case valueTranslation:
		args, err := evalEntries(v.entries, e)
		if err != nil {
			return nil, err
		}
		if e.session == nil {
			return nil, errMissingTranslation(v.name)
		}
		text, ok := e.session.translate(e.owner, v.name, args)
		if !ok {
			return nil, errMissingTranslation(v.name)
		}
		return text, nil
	case valueToken:
		return nil, nil
	case valueList:
		out := make(pxl.List, len(v.items))
		for i, x := range v.items {
			r, err := eval(x, e)
			if err != nil {
				return nil, err
			}
			out[i] = r
		}
		return out, nil
	case valueObject:
		return evalEntries(v.entries, e)
	default:
		return v.literal, nil
	}
}

func evalEntries(entries []entryModel, e evalEnv) (pxl.Map, error) {
	out := make(pxl.Map, len(entries))
	for _, x := range entries {
		r, err := eval(x.value, e)
		if err != nil {
			return nil, err
		}
		out[x.name] = r
	}
	return out, nil
}

func errMissingTranslation(key string) error {
	return plxerr.New(plxerr.PropValueInvalid, "translation %s is missing", key) //nolint:wrapcheck // A new Plux error.
}

// readsSensitive says whether v shows a sensitive value or anything computed
// from one: such a value is masked, never recorded and never in a snapshot.
func (e evalEnv) readsSensitive(v *valueModel) bool {
	if v == nil {
		return false
	}
	if v.program != nil && e.programReadsSensitive(v.program) {
		return true
	}
	for _, x := range v.items {
		if e.readsSensitive(x) {
			return true
		}
	}
	for _, x := range v.entries {
		if e.readsSensitive(x.value) {
			return true
		}
	}
	return false
}

// readsRoot says whether v reads something under one of the roots.
func (v *valueModel) readsRoot(roots ...string) bool {
	if v == nil {
		return false
	}
	return v.program != nil && slices.ContainsFunc(v.program.reads, func(r []string) bool { return slices.Contains(roots, r[0]) }) ||
		slices.ContainsFunc(v.items, func(x *valueModel) bool { return x.readsRoot(roots...) }) ||
		slices.ContainsFunc(v.entries, func(x entryModel) bool { return x.value.readsRoot(roots...) })
}

func (e evalEnv) programReadsSensitive(p *program) bool {
	for _, r := range p.reads {
		if e.sensitivePath(r) {
			return true
		}
	}
	return false
}

// sensitivePath says whether a path names a sensitive value or an object
// that holds one.
func (e evalEnv) sensitivePath(path []string) bool {
	if r := e.added(path[0]); r != nil {
		if r.alias != nil {
			return r.alias.scope.sensitivePath(append([]string{r.alias.form}, path[1:]...))
		}
		return sensitiveField(r.sensitive, path[1:])
	}
	if s := e.scope(path[0]); s != nil {
		return s.sensitivePath(path[1:])
	}
	if e.session == nil {
		return false
	}
	if path[0] == "data" {
		return e.sensitiveData(path[1:])
	}
	return path[0] == "user" && sensitiveField(e.session.rel.sensitiveUser, path[1:])
}

func sensitiveField(fields map[string]bool, path []string) bool {
	if fields[""] {
		return true
	}
	if len(path) == 0 {
		return len(fields) > 0
	}
	return fields[path[0]]
}

// sameValue is deep equality.
func sameValue(a, b pxl.Value) bool {
	switch x := a.(type) {
	case pxl.List:
		y, ok := b.(pxl.List)
		return ok && slices.EqualFunc(x, y, sameValue)
	case pxl.Map:
		y, ok := b.(pxl.Map)
		return ok && maps.EqualFunc(x, y, sameValue)
	case decimal.Decimal:
		y, ok := b.(decimal.Decimal)
		return ok && x.String() == y.String()
	case pxl.Money:
		y, ok := b.(pxl.Money)
		return ok && x.String() == y.String()
	}
	switch b.(type) {
	case pxl.List, pxl.Map, decimal.Decimal, pxl.Money:
		return false // These cannot be compared with ==.
	}
	return a == b
}
