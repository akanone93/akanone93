// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// snapshotVersion is the format below. A session lives for minutes, so an
// older format is not read: the person dials again.
const snapshotVersion = 1

// savedSession is a snapshot (CHN-012): everything a session needs to go on
// but sensitive values and what was computed from them, which start again
// from their defaults, and computed entries, which are computed again.
// Documents are named by their IDs and entries by their names, which cannot
// change in a release.
type savedSession struct {
	Version       int                        `json:"v"`
	App           string                     `json:"app"`
	Environment   string                     `json:"environment"`
	Release       int64                      `json:"release"`
	Locale        string                     `json:"locale"`
	Subject       string                     `json:"subject,omitempty"`
	Authenticated bool                       `json:"authenticated,omitempty"`
	User          map[string]any             `json:"user,omitempty"`
	State         *savedScope                `json:"state,omitempty"`
	Plugins       map[string]savedScope      `json:"plugins,omitempty"`
	Pages         []savedPage                `json:"pages,omitempty"`
	Parts         map[string]json.RawMessage `json:"parts,omitempty"`
}

// savedPage is a page of the stack.
type savedPage struct {
	Page       string                    `json:"page"`
	Params     map[string]any            `json:"params,omitempty"`
	State      savedScope                `json:"state"`
	Components map[string]savedComponent `json:"components,omitempty"`
}

// savedComponent is the state of a component on a page.
type savedComponent struct {
	Component string     `json:"component"`
	State     savedScope `json:"state"`
}

// savedScope is the state of a scope: the entries that differ from their
// defaults.
type savedScope struct {
	Entries map[string]any       `json:"entries,omitempty"`
	Forms   map[string]savedForm `json:"forms,omitempty"`
}

func (s savedScope) empty() bool { return len(s.Entries) == 0 && len(s.Forms) == 0 }

// savedForm is what a person has filled in.
type savedForm struct {
	Values  map[string]any `json:"values,omitempty"`
	Dirty   []string       `json:"dirty,omitempty"`
	Touched []string       `json:"touched,omitempty"`
	Status  string         `json:"status"`
}

// errSnapshot refuses a snapshot. What it says is fixed text: a snapshot
// holds personal data, so no part of it is repeated.
func errSnapshot(why string) error {
	return plxerr.New(plxerr.TextSessionUnknown, "the session cannot go on: %s", why) //nolint:wrapcheck // A new Plux error.
}

// Snapshot is everything needed to go on with the session elsewhere, as
// JSON that is the same for the same session.
func (s *Session) Snapshot() ([]byte, error) {
	doc := savedSession{
		Version: snapshotVersion, App: s.rel.app.id, Environment: s.rel.environment, Release: s.rel.sequence,
		Locale: s.locale.tag, Subject: s.subject, Authenticated: s.authenticated, Parts: s.parts,
	}
	doc.User = map[string]any{}
	for _, d := range s.rel.app.user {
		if v := s.user[d.name]; v != nil && !d.sensitive {
			doc.User[d.name] = pxl.ToJSON(d.typ, v)
		}
	}
	if app := s.app.save(); !app.empty() {
		doc.State = &app
	}
	doc.Plugins = map[string]savedScope{}
	for id, st := range s.plugins {
		// One without an entry too: its data and its runs go on although no
		// page of it is open.
		doc.Plugins[id] = st.save()
	}
	for _, p := range s.pages {
		doc.Pages = append(doc.Pages, p.save())
	}
	data, err := encodeSnapshot(doc)
	if err != nil {
		return nil, err
	}
	return data, s.rel.checkSnapshotSize(data)
}

func (r *Release) checkSnapshotSize(data []byte) error {
	if limit := r.limits.Get(limits.UssdSessionStateBytes); int64(len(data)) > limit {
		return plxerr.New(plxerr.LimitExceeded, "the session state has %d bytes, %s allows %d", len(data), limits.UssdSessionStateBytes, limit)
	}
	return nil
}

// encodeSnapshot writes the fields in a fixed order and the keys of every
// map sorted.
func encodeSnapshot(doc savedSession) ([]byte, error) {
	var b bytes.Buffer
	enc := json.NewEncoder(&b)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(doc); err != nil {
		return nil, fmt.Errorf("textrt: encode the snapshot: %w", err)
	}
	return bytes.TrimSuffix(b.Bytes(), []byte("\n")), nil
}

func (p *pageInstance) save() savedPage {
	out := savedPage{Page: p.model.id, Params: map[string]any{}, State: p.state.save(), Components: map[string]savedComponent{}}
	for _, d := range p.model.params {
		if !p.sensitive[d.name] && d.typ != nil {
			out.Params[d.name] = pxl.ToJSON(d.typ, p.params[d.name])
		}
	}
	for path, c := range p.saved {
		out.Components[path] = c
	}
	for path, c := range p.components {
		if saved := c.state.save(); !saved.empty() {
			out.Components[path] = savedComponent{Component: c.model.id, State: saved}
		}
	}
	return out
}

// save gives the entries of a scope that a snapshot keeps.
func (s *scopeState) save() savedScope {
	out := savedScope{Entries: map[string]any{}, Forms: map[string]savedForm{}}
	for _, d := range s.decl.state {
		v := s.values[d.name]
		if d.computed != nil || d.typ == nil || s.sensitivePath([]string{d.name}) || (d.def.isLiteral() && sameValue(v, d.def.value())) {
			continue
		}
		out.Entries[d.name] = pxl.ToJSON(d.typ, v)
	}
	for _, f := range s.decl.forms {
		if saved := s.saveForm(f); saved != nil {
			out.Forms[f.name] = *saved
		}
	}
	return out
}

// saveForm gives what a person has filled in, nil when that is nothing. A
// sensitive field starts again empty, so it is not marked as changed.
func (s *scopeState) saveForm(f *formModel) *savedForm {
	state, _ := s.values[f.name].(pxl.Map)
	status, _ := state[formStatus].(string)
	values, dirty := s.formPart(f, formValues), s.formPart(f, formDirty)
	out := &savedForm{Values: map[string]any{}, Touched: sortedNames(s.formPart(f, formTouched)), Status: status}
	for _, x := range f.fields {
		if x.typ == nil || s.sensitivePath([]string{f.name, formValues, x.name}) {
			delete(dirty, x.name)
			continue
		}
		if !x.initial.isLiteral() || !sameValue(values[x.name], x.initial.value()) {
			out.Values[x.name] = pxl.ToJSON(x.typ, values[x.name])
		}
	}
	out.Dirty = sortedNames(dirty)
	if len(out.Values) == 0 && len(out.Dirty) == 0 && len(out.Touched) == 0 && status == formIdle {
		return nil
	}
	return out
}

// load sets the values of a snapshot. Everything in it must be declared,
// have its type and be allowed there.
func (s *scopeState) load(saved savedScope) error {
	values := pxl.Map{}
	for name, v := range s.values {
		values[name] = v
	}
	for name, raw := range saved.Entries {
		d := s.entry(name)
		if d == nil || d.computed != nil || d.sensitive || d.typ == nil {
			return errSnapshot("it holds an entry the release does not keep")
		}
		v, err := pxl.FromJSON(d.typ, raw)
		if err != nil {
			return errSnapshot("an entry does not have its type")
		}
		values[name] = v
	}
	for name, raw := range saved.Forms {
		f := s.form(name)
		if f == nil {
			return errSnapshot("it holds a form the release does not have")
		}
		state, _ := values[name].(pxl.Map)
		next, err := loadForm(f, state, raw)
		if err != nil {
			return err
		}
		values[name] = next
	}
	s.values = values
	for name := range saved.Forms {
		f := s.form(name)
		state, _ := s.values[name].(pxl.Map)
		s.values[name] = s.judged(f, state)
	}
	return nil
}

func loadForm(f *formModel, fresh pxl.Map, saved savedForm) (pxl.Map, error) {
	fields, _ := fresh[formValues].(pxl.Map)
	values := pxl.Map{}
	for _, x := range f.fields {
		values[x.name] = fields[x.name]
	}
	for name, raw := range saved.Values {
		x := f.field(name)
		if x == nil || x.sensitive || x.typ == nil {
			return nil, errSnapshot("it holds a field the release does not keep")
		}
		v, err := pxl.FromJSON(x.typ, raw)
		if err != nil {
			return nil, errSnapshot("a field does not have its type")
		}
		values[name] = v
	}
	dirty, known := marks(f, saved.Dirty)
	touched, also := marks(f, saved.Touched)
	if !known || !also {
		return nil, errSnapshot("it marks a field the release does not have")
	}
	return pxl.Map{
		formValues: values, formErrors: fresh[formErrors], formDirty: dirty, formTouched: touched, formStatus: saved.Status, "validating": false,
	}, nil
}

// marks sets the marks of the named fields; false when one is not there.
func marks(f *formModel, names []string) (pxl.Map, bool) {
	out := pxl.Map{}
	for _, x := range f.fields {
		out[x.name] = false
	}
	for _, name := range names {
		if _, ok := out[name]; !ok {
			return nil, false
		}
		out[name] = true
	}
	return out, true
}

// restore continues a session from a snapshot, which must be of this
// release. A snapshot of another one, of another format or with anything the
// release does not know is PLX-4500.
func restore(rel *Release, h Host, data []byte) (*Session, error) {
	if err := rel.checkSnapshotSize(data); err != nil {
		return nil, err
	}
	doc, err := decodeSnapshot(data)
	if err != nil {
		return nil, err
	}
	if doc.Version != snapshotVersion || doc.App != rel.app.id || doc.Environment != rel.environment || doc.Release != rel.sequence {
		return nil, errSnapshot("it is of another release")
	}
	s := blankSession(rel, h, doc.Locale, doc.Subject)
	if s.locale.tag != doc.Locale {
		return nil, errSnapshot("the release does not have its language")
	}
	if err := s.loadUser(doc); err != nil {
		return nil, err
	}
	if doc.Parts != nil {
		s.parts = doc.Parts
	}
	if err := s.openApp(doc.State); err != nil {
		return nil, err
	}
	for id, saved := range doc.Plugins {
		p := rel.pluginByID(id)
		if p == nil {
			return nil, errSnapshot("it holds a plugin the release does not have")
		}
		if _, err := s.pluginState(p, &saved); err != nil {
			return nil, err
		}
	}
	for i := range doc.Pages {
		if err := s.loadPage(&doc.Pages[i]); err != nil {
			return nil, err
		}
	}
	return s, nil
}

// decodeSnapshot reads the one form Snapshot writes: no unknown or repeated
// field, no other order, nothing after it.
func decodeSnapshot(data []byte) (savedSession, error) {
	var doc savedSession
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.UseNumber()
	dec.DisallowUnknownFields()
	if err := dec.Decode(&doc); err != nil {
		return doc, errSnapshot("it is not readable")
	}
	if _, err := dec.Token(); !errors.Is(err, io.EOF) {
		return doc, errSnapshot("something follows it")
	}
	again, err := encodeSnapshot(doc)
	if err != nil || !bytes.Equal(again, data) {
		return doc, errSnapshot("it is not in the form this runtime writes")
	}
	return doc, nil
}

func (r *Release) pluginByID(id string) *pluginModel {
	for _, p := range r.plugins {
		if p.id == id {
			return p
		}
	}
	return nil
}

func (s *Session) loadUser(doc savedSession) error {
	user := pxl.Map{"authenticated": doc.Authenticated}
	known := 0
	for _, d := range s.rel.app.user {
		user[d.name] = nil
		raw, ok := doc.User[d.name]
		if !ok {
			continue
		}
		known++
		if d.sensitive || d.typ == nil {
			return errSnapshot("it holds an attribute the release does not keep")
		}
		v, err := pxl.FromJSON(d.typ, raw)
		if err != nil {
			return errSnapshot("an attribute of the person does not have its type")
		}
		user[d.name] = v
	}
	if known != len(doc.User) {
		return errSnapshot("it holds an attribute the release does not have")
	}
	s.user, s.authenticated = user, doc.Authenticated
	return nil
}

func (s *Session) loadPage(saved *savedPage) error {
	p, ok := s.rel.page(saved.Page)
	if !ok || p.excluded {
		return errSnapshot("it holds a page the release does not have")
	}
	params, known := pxl.Map{}, 0
	for _, d := range p.params {
		raw, ok := saved.Params[d.name]
		if !ok {
			params[d.name] = s.withheld(d)
			continue
		}
		known++
		if d.sensitive || d.typ == nil {
			return errSnapshot("it holds a parameter the release does not keep")
		}
		v, err := pxl.FromJSON(d.typ, raw)
		if err != nil {
			return errSnapshot("a parameter does not have its type")
		}
		params[d.name] = v
	}
	if known != len(saved.Params) {
		return errSnapshot("it holds a parameter the page does not have")
	}
	for _, c := range saved.Components {
		if _, ok := p.plugin.component(c.Component); !ok {
			return errSnapshot("it holds a component the release does not have")
		}
	}
	_, err := s.open(p, params, nil, saved)
	return err
}

// withheld is the value of a parameter that was sensitive and so is not in
// the snapshot: its default, or an empty value of its type.
func (s *Session) withheld(d *paramModel) pxl.Value {
	if d.def != nil || d.typ == nil {
		return s.constantOf(d)
	}
	return pxl.EmptyValue(d.typ)
}
