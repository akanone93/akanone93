// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// dataPart is the name of the loaded values in a snapshot.
const dataPart = "data"

// dataLoader fills the data sources of a session (DAT-001) and keeps what
// the actions that reach the host share: approvals not yet used, and what is
// known of the persisted state.
//
// The executor calls load for a scope that opens, reload before each screen,
// save before Snapshot, and resume after a snapshot was restored.
type dataLoader struct {
	s      *Session
	specs  map[*sourceModel]*sourceSpec
	scopes map[*scopeState]scopeLoads
	// approvals are the transactions the person confirmed and no call has
	// used. They are not in the snapshot: when one is lost the person is
	// asked again.
	approvals map[approvalKey]Approval
	stored    map[*scopeState]map[string]*storedEntry
	// writes counts what the actions of the session wrote to the store, which
	// is a reason to read a database source again.
	writes int64
}

// scopeLoads is how far the sources of a scope are, by name.
type scopeLoads map[string]*sourceLoad

// sourceLoad is what a source gave the last time.
type sourceLoad struct {
	// reads is what the request read then.
	reads []pxl.Value
	// cursor, pages and items are where the next page begins (DAT-011).
	cursor       pxl.Value
	pages, items int64
}

func newLoader(s *Session) *dataLoader {
	return &dataLoader{
		s: s, specs: map[*sourceModel]*sourceSpec{}, scopes: map[*scopeState]scopeLoads{},
		approvals: map[approvalKey]Approval{}, stored: map[*scopeState]map[string]*storedEntry{},
	}
}

// loaderOf is the loader the handlers of a session share.
func loaderOf(s *Session) (*dataLoader, error) {
	if l, ok := s.loader.(*dataLoader); ok {
		return l, nil
	}
	return nil, stepError(kindCustom, plxerr.DataSourceUnavailable, "this session has no data layer")
}

func (l *dataLoader) spec(sc *scopeState, m *sourceModel) *sourceSpec {
	spec, ok := l.specs[m]
	if !ok {
		spec = readSource(m, sc.env.owner)
		spec.off = l.s.killed(controldoc.ScopeDataSource, m.id)
		l.specs[m] = spec
	}
	return spec
}

// load reads the persisted state of a scope that has just opened and fetches
// its sources. Called again, it fetches only those whose request reads
// something else than before.
func (l *dataLoader) load(ctx context.Context, sc *scopeState) {
	if sc != nil {
		l.loadPersisted(ctx, sc)
		l.fetchDue(ctx, sc)
	}
}

// fetchDue fetches the sources of a scope that have no value for what they
// ask now, and says whether there was one.
func (l *dataLoader) fetchDue(ctx context.Context, sc *scopeState) bool {
	loads := l.loadsOf(sc)
	done := map[string]bool{}
	for {
		spec := l.next(sc, loads, done)
		if spec == nil {
			return len(done) > 0
		}
		done[spec.model.name] = true
		l.fetch(ctx, sc, spec)
	}
}

func (l *dataLoader) loadsOf(sc *scopeState) scopeLoads {
	loads, ok := l.scopes[sc]
	if !ok {
		loads = scopeLoads{}
		l.scopes[sc] = loads
	}
	return loads
}

// next is the first source in order that has to be fetched and does not wait
// for another one. Sources that wait for each other go in order, so that
// each has a value or an error in the end.
func (l *dataLoader) next(sc *scopeState, loads scopeLoads, done map[string]bool) *sourceSpec {
	var due []*sourceSpec
	for _, m := range sc.decl.sources {
		spec := l.spec(sc, m)
		if was, ok := loads[m.name]; !done[m.name] && (!ok || (!spec.isStream() && !sameValue(pxl.List(was.reads), pxl.List(l.reads(sc, spec))))) {
			due = append(due, spec)
		}
	}
	for _, spec := range due {
		if !slices.ContainsFunc(due, func(x *sourceSpec) bool { return spec.waits[x.model.name] }) {
			return spec
		}
	}
	if len(due) > 0 {
		return due[0]
	}
	return nil
}

func (l *dataLoader) reads(sc *scopeState, spec *sourceSpec) []pxl.Value {
	env := sc.view()
	out := make([]pxl.Value, len(spec.reads))
	for i, r := range spec.reads {
		out[i] = env.read(r)
	}
	if spec.database != nil {
		out = append(out, l.writes)
	}
	return out
}

// reload fetches the sources in sight whose request has changed: those of
// the app, of the plugins and of the page on top. It also reads the stored
// state of the components that were shown for the first time. It says whether
// a screen made before the call is out of date; the runner then runs the
// triggers of what was loaded before the next one is made.
func (l *dataLoader) reload(ctx context.Context) bool {
	changed := false
	for _, sc := range l.inSight() {
		if _, opened := l.scopes[sc]; opened && l.fetchDue(ctx, sc) {
			changed = true
		}
	}
	if top := l.s.top(); top != nil {
		for _, path := range slices.Sorted(maps.Keys(top.components)) {
			if l.loadPersisted(ctx, top.components[path].state) {
				changed = true
			}
		}
	}
	return changed
}

func (l *dataLoader) inSight() []*scopeState {
	out := []*scopeState{l.s.app}
	for _, p := range l.s.rel.plugins {
		if sc, ok := l.s.plugins[p.id]; ok {
			out = append(out, sc)
		}
	}
	if top := l.s.top(); top != nil {
		out = append(out, top.state)
	}
	return out
}

// fetch loads a source for the first time or again. A failure is data: it is
// reported, and shown under `error`.
func (l *dataLoader) fetch(ctx context.Context, sc *scopeState, spec *sourceSpec) {
	if err := l.refresh(ctx, sc, spec, false); err != nil {
		l.fail(sc, spec, err)
	}
}

// refresh asks for the value of a source, or for its next page. The error is
// the request's; one of the answer is put into the source and is not given,
// as a device's refreshData does not fail for it.
func (l *dataLoader) refresh(ctx context.Context, sc *scopeState, spec *sourceSpec, more bool) error {
	loads := l.loadsOf(sc)
	at := loads[spec.model.name]
	if at == nil || !more {
		at = &sourceLoad{}
		loads[spec.model.name] = at
	}
	at.reads = l.reads(sc, spec)
	if err := spec.allowed(); err != nil {
		return err
	}
	env := sc.view()
	switch spec.model.kind {
	case fbs.DataSourceKindStatic:
		return l.took(sc, spec, at, jsonOf(spec.static), more)
	case fbs.DataSourceKindDatabase:
		return l.watch(ctx, sc, spec, env)
	default:
	}
	if l.s.onMocks() {
		return l.showMock(sc, spec)
	}
	values, err := spec.inputs(env)
	if err != nil {
		return err
	}
	if spec.model.kind == fbs.DataSourceKindFunction {
		raw, err := l.s.invokeForSource(ctx, spec, values)
		if err != nil {
			return err
		}
		return l.took(sc, spec, at, raw, more)
	}
	if spec.page != nil {
		maps.Copy(values, at.pageParams(spec.page))
	}
	raw, err := l.s.send(ctx, &request{source: spec, requestSpec: spec.requestSpec, values: values, plugin: spec.owner.key})
	if err != nil {
		return err
	}
	return l.took(sc, spec, at, raw, more)
}

func (spec *sourceSpec) inputs(env evalEnv) (pxl.Map, error) {
	values, err := evalEntries(spec.params, env)
	if err != nil {
		return nil, invalidInput("a parameter of source %s could not be evaluated", spec.model.name)
	}
	return values, nil
}

// pageParams are the parameters that ask for the next page.
func (a *sourceLoad) pageParams(p *pageSpec) pxl.Map {
	out := pxl.Map{}
	if p.sizeParam != "" {
		out[p.sizeParam] = p.size
	}
	switch p.style {
	case pageByCursor:
		if a.cursor != nil {
			out[p.cursorParam] = a.cursor
		}
	case pageByNumber:
		out[p.numberParam] = p.first + a.pages
	case pageByOffset:
		out[p.offsetParam] = a.items
	}
	return out
}

// took puts an answer into its source, after the pages before it when it is
// a further one.
func (l *dataLoader) took(sc *scopeState, spec *sourceSpec, at *sourceLoad, raw any, more bool) error {
	value, err := spec.mapped(sc, raw)
	if err != nil {
		l.fail(sc, spec, err)
		return nil
	}
	hasMore := false
	if list, ok := value.(pxl.List); ok && spec.page != nil {
		hasMore = at.advance(spec.page, raw, len(list))
		if before, ok := envelopeOf(sc, spec)["value"].(pxl.List); ok && more {
			value = append(slices.Clone(before), list...)
		}
	}
	sc.setData(spec.model.name, pxl.Map{"value": value, "loading": false, "error": nil, "hasMore": hasMore, "status": "ready"})
	return nil
}

// advance moves to the page after one with n items, and says whether there
// is one.
func (a *sourceLoad) advance(p *pageSpec, raw any, n int) bool {
	a.pages++
	a.items += int64(n)
	a.cursor = nil
	if p.style == pageByCursor {
		if next, err := selectJSON(raw, p.nextCursor); err == nil {
			a.cursor = untypedJSON(next)
		}
	}
	if p.moreSelector != "" {
		if v, err := selectJSON(raw, p.moreSelector); err == nil {
			if more, ok := v.(bool); ok {
				return more
			}
		}
	}
	if p.style == pageByCursor {
		return a.cursor != nil
	}
	return int64(n) >= p.size
}

// mapping reads the answers of the source's server.
func (spec *sourceSpec) mapping() mapping { return mapping{minorUnits: spec.minorUnits} }

// mapped gives an answer the type of its source (DAT-004): what the selector
// finds, or what the transform makes of it.
func (spec *sourceSpec) mapped(sc *scopeState, raw any) (pxl.Value, error) {
	selected, err := selectJSON(raw, spec.selector)
	if err != nil {
		return nil, err
	}
	if spec.transform == nil || spec.responseType == "" {
		at := spec.selector
		if at == "" {
			at = "response"
		}
		return spec.mapping().value(spec.model.typ, selected, at)
	}
	t, err := spec.owner.typeOf(spec.responseType)
	if err != nil {
		return nil, err
	}
	response, err := spec.mapping().value(t, selected, "response")
	if err != nil {
		return nil, err
	}
	out, err := eval(spec.transform, sc.view().with("response", response))
	if err != nil {
		return nil, errMapping("the transform of source %s failed", spec.model.name)
	}
	typed, ok := conform(spec.model.typ, out)
	if !ok {
		return nil, errMapping("the transform of source %s does not give a %s", spec.model.name, spec.model.typ)
	}
	return typed, nil
}

func envelopeOf(sc *scopeState, spec *sourceSpec) pxl.Map {
	m, _ := sc.data[spec.model.name].(pxl.Map)
	return m
}

// fail reports an error of a source and shows it.
func (l *dataLoader) fail(sc *scopeState, spec *sourceSpec, err error) {
	show(sc, spec, err)
	var e *plxerr.Error
	if errors.As(err, &e) {
		err = e.WithDetail("plugin", spec.owner.key).WithDetail("source", spec.model.name)
	}
	l.s.report(err)
}

// show puts an error under a source. A value it had stays.
func show(sc *scopeState, spec *sourceSpec, err error) {
	was := envelopeOf(sc, spec)
	status := "ready"
	if was["value"] == nil {
		status = "error"
	}
	sc.setData(spec.model.name, pxl.Map{"value": was["value"], "loading": false, "error": errorValue(err), "hasMore": was["hasMore"] == true, "status": status})
}

// savedLoads are the loaded values in a snapshot, by the scope and the name
// of the source. A choice on the next screen must mean what was shown, so
// they are not asked for again. A value whose type holds a sensitive field
// is left out and is asked for again.
type savedLoads struct {
	Version int                             `json:"v"`
	Scopes  map[string]map[string]savedLoad `json:"scopes"`
}

type savedLoad struct {
	Withheld bool            `json:"withheld,omitempty"`
	Value    any             `json:"value,omitempty"`
	Error    *savedDataError `json:"error,omitempty"`
	HasMore  bool            `json:"hasMore,omitempty"`
	Cursor   any             `json:"cursor,omitempty"`
	Pages    int64           `json:"pages,omitempty"`
	Items    int64           `json:"items,omitempty"`
}

type savedDataError struct {
	Kind       string `json:"kind"`
	Message    string `json:"message"`
	Code       string `json:"code,omitempty"`
	Status     int64  `json:"status,omitempty"`
	MessageKey string `json:"messageKey,omitempty"`
}

// scopeNames gives the scopes a snapshot has by name: a page by its place in
// the stack, since the same page may be there twice.
func (l *dataLoader) scopeNames() map[string]*scopeState {
	out := map[string]*scopeState{"app": l.s.app}
	for id, sc := range l.s.plugins {
		out["plugin/"+id] = sc
	}
	for i, p := range l.s.pages {
		out[fmt.Sprintf("page/%d/%s", i, p.model.id)] = p.state
	}
	return out
}

// save puts the loaded values into the snapshot and forgets the scopes that
// are closed.
func (l *dataLoader) save() error {
	doc := savedLoads{Version: snapshotVersion, Scopes: map[string]map[string]savedLoad{}}
	open := map[*scopeState]bool{}
	for name, sc := range l.scopeNames() {
		open[sc] = true
		loads := l.scopes[sc]
		if loads == nil {
			continue
		}
		saved := map[string]savedLoad{}
		for source, at := range loads {
			if m := sc.source(source); m != nil {
				saved[source] = l.saveLoad(sc, m, at)
			}
		}
		doc.Scopes[name] = saved
	}
	maps.DeleteFunc(l.scopes, func(sc *scopeState, _ scopeLoads) bool { return !open[sc] })
	maps.DeleteFunc(l.stored, func(sc *scopeState, _ map[string]*storedEntry) bool { return !open[sc] })
	data, err := json.Marshal(doc)
	if err != nil {
		return fmt.Errorf("textrt: encode the loaded values: %w", err)
	}
	l.s.parts[dataPart] = data
	return nil
}

func (s *scopeState) source(name string) *sourceModel {
	for _, m := range s.decl.sources {
		if m.name == name {
			return m
		}
	}
	return nil
}

func (l *dataLoader) saveLoad(sc *scopeState, m *sourceModel, at *sourceLoad) savedLoad {
	envelope := envelopeOf(sc, l.spec(sc, m))
	value := envelope["value"]
	if value != nil {
		// A database source has the types of its collection, which are not
		// checked against the one it declares.
		if _, fits := conform(m.typ, value); !fits || m.typ == nil || sc.derived[derivedData(m.name)] || l.s.sensitiveType(sc.env.owner, m.typ, nil) {
			return savedLoad{Withheld: true}
		}
	}
	out := savedLoad{HasMore: envelope["hasMore"] == true, Cursor: jsonOf(at.cursor), Pages: at.pages, Items: at.items}
	if value != nil {
		out.Value = pxl.ToJSON(m.typ, value)
	}
	if e, ok := envelope["error"].(pxl.Map); ok {
		saved := &savedDataError{}
		saved.Kind, _ = e["kind"].(string)
		saved.Message, _ = e["message"].(string)
		saved.Code, _ = e["code"].(string)
		saved.Status, _ = e["status"].(int64)
		saved.MessageKey, _ = e[detailMessageKey].(string)
		out.Error = saved
	}
	return out
}

// resume puts the values of a restored snapshot back and asks again for
// those that were left out of it. The persisted entries that a snapshot does
// not hold are read from the store.
func (l *dataLoader) resume(ctx context.Context) error {
	if err := l.s.resumeRollouts(); err != nil {
		return err
	}
	names := l.scopeNames()
	for _, name := range slices.Sorted(maps.Keys(names)) {
		l.resumePersisted(ctx, names[name])
	}
	doc, err := l.savedDoc()
	if err != nil {
		return err
	}
	var again []func()
	for _, name := range slices.Sorted(maps.Keys(doc.Scopes)) {
		sc := names[name]
		if sc == nil {
			return errSnapshot("it holds values of a scope that is not open")
		}
		withheld, err := l.restoreScope(sc, doc.Scopes[name])
		if err != nil {
			return err
		}
		for _, m := range withheld {
			again = append(again, func() { quietly(sc, func() { l.fetch(ctx, sc, l.spec(sc, m)) }) })
		}
	}
	for _, fetch := range again {
		fetch()
	}
	for sc, loads := range l.scopes {
		for source, at := range loads {
			at.reads = l.reads(sc, l.spec(sc, sc.source(source)))
		}
	}
	return nil
}

// savedDoc reads the loaded values of the snapshot; it is empty when the
// snapshot has none.
func (l *dataLoader) savedDoc() (savedLoads, error) {
	var doc savedLoads
	raw, ok := l.s.parts[dataPart]
	if !ok {
		return doc, nil
	}
	if decodeNumbers(raw, &doc) != nil || doc.Version != snapshotVersion {
		return doc, errSnapshot("its loaded values are not readable")
	}
	return doc, nil
}

// restoreScope puts the values of one scope back and returns the sources
// whose values the snapshot left out.
func (l *dataLoader) restoreScope(sc *scopeState, saved map[string]savedLoad) ([]*sourceModel, error) {
	loads := scopeLoads{}
	l.scopes[sc] = loads
	var withheld []*sourceModel
	for _, source := range slices.Sorted(maps.Keys(saved)) {
		m := sc.source(source)
		switch {
		case m == nil:
			return nil, errSnapshot("it holds a value of a source the release does not have")
		case saved[source].Withheld:
			withheld = append(withheld, m)
		default:
			if err := l.restoreLoad(sc, m, saved[source], loads); err != nil {
				return nil, err
			}
		}
	}
	return withheld, nil
}

func (l *dataLoader) restoreLoad(sc *scopeState, m *sourceModel, saved savedLoad, loads scopeLoads) error {
	envelope := pxl.Map{"value": nil, "loading": false, "error": nil, "hasMore": saved.HasMore, "status": "ready"}
	if saved.Value != nil {
		if m.typ == nil || l.s.sensitiveType(sc.env.owner, m.typ, nil) {
			return errSnapshot("it holds a value the release does not keep")
		}
		v, err := pxl.FromJSON(m.typ, saved.Value)
		if err != nil {
			return errSnapshot("a loaded value does not have its type")
		}
		envelope["value"] = v
	}
	if e := saved.Error; e != nil {
		shown := pxl.Map{"kind": e.Kind, "message": e.Message, "code": nil, "status": nil}
		if e.Code != "" {
			shown["code"] = e.Code
		}
		if e.Status != 0 {
			shown["status"] = e.Status
		}
		if e.MessageKey != "" {
			shown[detailMessageKey] = e.MessageKey
		}
		envelope["error"] = shown
		if saved.Value == nil {
			envelope["status"] = "error"
		}
	}
	loads[m.name] = &sourceLoad{cursor: untypedJSON(saved.Cursor), pages: saved.Pages, items: saved.Items}
	quietly(sc, func() { sc.setData(m.name, envelope) })
	return nil
}

// quietly changes a scope without telling the triggers that watch it: what
// happens when a scope opens or a session resumes is no change of state.
func quietly(sc *scopeState, change func()) {
	var restore []func()
	var each func(x *scopeState)
	each = func(x *scopeState) {
		changes, loads := slices.Clone(x.changes), slices.Clone(x.loads)
		restore = append(restore, func() { x.changes, x.loads = changes, loads })
		for _, in := range x.inner {
			each(in)
		}
	}
	each(sc)
	change()
	for _, f := range restore {
		f()
	}
}

// sourceOf finds a source by name as the documents see it: the page's before
// the plugin's and the app's.
func (l *dataLoader) sourceOf(env evalEnv, name string) (*scopeState, *sourceSpec) {
	for _, sc := range []*scopeState{env.page, env.plugin, env.app} {
		if sc == nil {
			continue
		}
		if m := sc.source(name); m != nil {
			return sc, l.spec(sc, m)
		}
	}
	return nil, nil
}

// runRefreshData loads a source again, or its next page (DAT-011).
func runRefreshData(ctx context.Context, c *actionCall) (actionResult, error) {
	name, ok := c.input["source"].(string)
	if !ok {
		return actionResult{}, invalidInput("refreshData: source is not a string")
	}
	l, err := loaderOf(c.session)
	if err != nil {
		return actionResult{}, err
	}
	sc, spec := l.sourceOf(c.env, name)
	if spec == nil {
		return actionResult{}, stepError(kindCustom, plxerr.DataSourceUnavailable, "refreshData: there is no data source %s", name)
	}
	more := c.input["more"] == true
	if spec.isStream() || (more && (spec.page == nil || envelopeOf(sc, spec)["hasMore"] != true)) {
		return actionResult{}, nil
	}
	if err := l.refresh(ctx, sc, spec, more); err != nil {
		show(sc, spec, err) // The run reports it.
		return actionResult{}, err
	}
	return actionResult{}, nil
}

// runAPICall runs an operation of a source (DAT-001).
func runAPICall(ctx context.Context, c *actionCall) (actionResult, error) {
	op, err := operationOf(c)
	if err != nil {
		return actionResult{}, err
	}
	if op.confirmation() != nil {
		return op.askContent(ctx)
	}
	if op.mapping() != nil {
		return op.confirmed(ctx)
	}
	return op.call(ctx, nil)
}

// operationCall is an apiCall step with what it names.
type operationCall struct {
	c      *actionCall
	loader *dataLoader
	spec   *sourceSpec
	op     *operationSpec
	input  pxl.Map
}

func operationOf(c *actionCall) (*operationCall, error) { return findOperation(c, "operation") }

// findOperation finds the operation an input names as `<source>.<operation>`.
func findOperation(c *actionCall, input string) (*operationCall, error) {
	ref, err := c.text(input)
	if err != nil {
		return nil, err
	}
	l, err := loaderOf(c.session)
	if err != nil {
		return nil, err
	}
	name, operation, _ := strings.Cut(ref, ".")
	_, spec := l.sourceOf(c.env, name)
	if spec == nil || spec.operations[operation] == nil {
		return nil, stepError(kindCustom, plxerr.DataSourceUnavailable, "%s: there is no operation %s", c.action.Name, ref)
	}
	out := &operationCall{c: c, loader: l, spec: spec, op: spec.operations[operation], input: pxl.Map{}}
	if m, ok := c.input["input"].(pxl.Map); ok {
		out.input = m
	}
	if out.op.transfer {
		return nil, stepError(kindCustom, plxerr.ChannelElementRefused, "%s: %s moves a file, which a text channel cannot", c.action.Name, ref)
	}
	return out, spec.reachable()
}

// mapping is what the person must confirm of the operation, or nil.
func (o *operationCall) mapping() *transactionMapping {
	if o.op.mutates(o.spec.model.kind) {
		return o.spec.transaction
	}
	return nil
}

func (o *operationCall) request(approval *Approval) *request {
	r := &request{
		source: o.spec, operation: o.op.name, requestSpec: o.op.requestSpec, values: o.input, plugin: o.spec.owner.key, approval: approval,
	}
	if o.c.plugin != nil {
		r.plugin = o.c.plugin.key
	}
	if r.graphql() {
		r.path = o.spec.path
	}
	if o.op.mutates(o.spec.model.kind) {
		r.key = o.c.key
	}
	return r
}

// call sends the operation and gives its typed output.
func (o *operationCall) call(ctx context.Context, approval *Approval) (actionResult, error) {
	if o.c.session.onMocks() {
		return actionResult{}, nil // as a device that shows mocks answers
	}
	raw, err := o.c.session.send(ctx, o.request(approval))
	if err != nil {
		return actionResult{}, err
	}
	if o.op.output == "" {
		return actionResult{}, nil
	}
	t, err := o.spec.owner.typeOf(o.op.output)
	if err != nil {
		return actionResult{}, err
	}
	selected, err := selectJSON(raw, o.op.selector)
	if err != nil {
		return actionResult{}, err
	}
	v, err := o.spec.mapping().value(t, selected, "response")
	if err != nil {
		return actionResult{}, err
	}
	return actionResult{output: v, sensitive: o.c.anySensitive() || o.c.session.sensitiveType(o.spec.owner, t, nil)}, nil
}
