// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// partRun is the runner's piece of a snapshot, and runsVersion its format.
const (
	partRun     = "run"
	runsVersion = 1
)

// savedRuns is what a runner needs to go on elsewhere (CHN-012): the runs
// that wait and those under them. Graphs and steps are named by their IDs.
// Whatever is sensitive, or was computed from something that is, is left out
// and is null afterwards.
type savedRuns struct {
	Version int              `json:"v"`
	ID      string           `json:"id"`
	Runs    int64            `json:"runs"`
	Loaded  []string         `json:"loaded,omitempty"`
	Until   map[string]int64 `json:"until,omitempty"`
	Handoff *savedHandoff    `json:"handoff,omitempty"`
	Notices []notice         `json:"notices,omitempty"`
	Stack   []savedRun       `json:"stack,omitempty"`
}

// savedHandoff is the runtime's own page; Page is empty for one the release
// does not have.
type savedHandoff struct {
	Page string `json:"page,omitempty"`
}

type savedRun struct {
	Number   int64            `json:"n"`
	Trigger  string           `json:"trigger"`
	Started  int64            `json:"started"`
	Elapsed  int64            `json:"elapsed"`
	Executed int64            `json:"executed"`
	Traced   int64            `json:"traced,omitempty"`
	Detached bool             `json:"detached,omitempty"`
	Secret   bool             `json:"secret,omitempty"`
	Env      savedEnv         `json:"env"`
	Vars     *savedScope      `json:"vars,omitempty"`
	Frames   []savedFrame     `json:"frames"`
	Undo     []savedChange    `json:"undo,omitempty"`
	Forms    []savedFormRef   `json:"forms,omitempty"`
	Question *question        `json:"question,omitempty"`
	Wait     *savedWait       `json:"wait,omitempty"`
	Handles  *savedHandledRun `json:"handles,omitempty"`
}

// savedEnv is what a run sees besides the scopes of its page: the
// components around it, the outermost first, and the rows of lists.
type savedEnv struct {
	Plugin     string             `json:"plugin,omitempty"`
	Page       *int               `json:"page,omitempty"`
	Components []savedInstanceRef `json:"components,omitempty"`
	Roots      []savedRoot        `json:"roots,omitempty"`
}

type savedInstanceRef struct {
	Path      string    `json:"path"`
	Component string    `json:"component"`
	Props     savedRoot `json:"props"`
}

type savedRoot struct {
	Name string `json:"name"`
	// Form is set for the root of a FormScope, which stands for a form.
	Form   string   `json:"form,omitempty"`
	Value  any      `json:"value"`
	Hidden []string `json:"hidden,omitempty"`
}

type savedFrame struct {
	Kind frameKind `json:"kind"`
	// Plugin and Graph name the graph of a run or a flow; the other kinds are
	// in the one before.
	Plugin  string                 `json:"plugin,omitempty"`
	Graph   string                 `json:"graph,omitempty"`
	Value   any                    `json:"value,omitempty"`
	Secret  bool                   `json:"secret,omitempty"`
	Index   int64                  `json:"index,omitempty"`
	Step    string                 `json:"step,omitempty"`
	Records map[string]savedRecord `json:"records,omitempty"`
	Exec    *savedExecution        `json:"exec,omitempty"`
}

type savedRecord struct {
	Output any `json:"output,omitempty"`
	Error  any `json:"error,omitempty"`
}

type savedExecution struct {
	Attempts int            `json:"attempts"`
	Again    bool           `json:"again,omitempty"`
	Key      string         `json:"key"`
	Started  int64          `json:"started"`
	Input    map[string]any `json:"input,omitempty"`
	Hidden   []string       `json:"hidden,omitempty"`
	Applied  bool           `json:"applied,omitempty"`
	Undo     []savedChange  `json:"undo,omitempty"`
	Body     *savedBody     `json:"body,omitempty"`
}

type savedBody struct {
	Start  string   `json:"start,omitempty"`
	Items  []any    `json:"items,omitempty"`
	Index  int64    `json:"index,omitempty"`
	Secret bool     `json:"secret,omitempty"`
	Lanes  []string `json:"lanes,omitempty"`
}

type savedChange struct {
	Scope string `json:"scope"`
	Path  string `json:"path"`
	Value any    `json:"value"`
}

type savedFormRef struct {
	Scope string `json:"scope"`
	Form  string `json:"form"`
}

// savedWait has the page's place in the stack, -1 for the runtime's own.
type savedWait struct {
	Page  int  `json:"page"`
	Over  bool `json:"over,omitempty"`
	Value any  `json:"value,omitempty"`
}

type savedHandledRun struct {
	Kind    string     `json:"kind"`
	Code    int        `json:"code"`
	Message string     `json:"message"`
	Own     string     `json:"own,omitempty"`
	Status  int64      `json:"status,omitempty"`
	Key     string     `json:"key,omitempty"`
	Owner   errorOwner `json:"owner"`
	Page    *int       `json:"page,omitempty"`
	Plugin  string     `json:"plugin,omitempty"`
}

// save puts everything that waits into the session's snapshot. It is called
// before Snapshot, once the last call of the runner has returned.
func (r *graphRunner) save() error {
	s := r.session
	doc := savedRuns{Version: runsVersion, ID: r.count.id, Runs: r.count.runs, Loaded: sortedKeys(r.loaded), Until: map[string]int64{}}
	now := s.host.Now()
	for key, until := range r.throttled {
		if until > now.UnixMilli() {
			doc.Until[key] = until
		}
	}
	if s.handedOff != nil {
		doc.Handoff = &savedHandoff{}
		if s.handedOff.target != nil {
			doc.Handoff.Page = s.handedOff.target.id
		}
	}
	for _, n := range s.notices {
		if !n.sensitive {
			doc.Notices = append(doc.Notices, n)
		}
	}
	for _, x := range r.stack {
		if len(x.trace) > 0 {
			// It is under a run that waits: what it did is told here too.
			r.traceRun(x, pathEnd{}, TraceWaiting)
		}
		doc.Stack = append(doc.Stack, r.saveRun(x, now))
	}
	data, err := encodeRuns(doc)
	if err != nil {
		return err
	}
	s.parts[partRun] = data
	return nil
}

func encodeRuns(doc savedRuns) (json.RawMessage, error) {
	var b bytes.Buffer
	enc := json.NewEncoder(&b)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(doc); err != nil {
		return nil, fmt.Errorf("textrt: encode the runs: %w", err)
	}
	return bytes.TrimSuffix(b.Bytes(), []byte("\n")), nil
}

func (r *graphRunner) saveRun(x *run, now time.Time) savedRun {
	out := savedRun{
		Number: x.number, Trigger: x.trigger, Started: x.started.UnixMilli(), Elapsed: x.clock(now).Milliseconds(), Executed: x.executed,
		Traced: x.traced, Detached: x.detached, Secret: x.secret, Env: r.saveEnv(x), Undo: r.saveChanges(x.undo), Question: x.question,
	}
	if x.vars != nil {
		if vars := x.vars.save(); !vars.empty() {
			out.Vars = &vars
		}
	}
	for _, f := range x.frames {
		out.Frames = append(out.Frames, r.saveFrame(f))
	}
	for _, ref := range x.forms {
		if name, ok := r.scopeName(ref.scope); ok {
			out.Forms = append(out.Forms, savedFormRef{Scope: name, Form: ref.form.name})
		}
	}
	if w := x.wait; w != nil {
		out.Wait = &savedWait{Page: slices.Index(r.session.pages, w.page), Over: w.over}
		if !w.sensitive {
			out.Wait.Value = saveValue(w.value)
		}
	}
	if h := x.handles; h != nil {
		e := h.failure
		out.Handles = &savedHandledRun{
			Kind: kindName(e.kind), Code: int(e.code), Message: e.message, Own: e.own, Status: e.status, Key: e.messageKey, Owner: h.owner,
			Page: r.pageIndex(h.page),
		}
		if h.plugin != nil {
			out.Handles.Plugin = h.plugin.id
		}
	}
	return out
}

func (r *graphRunner) pageIndex(p *pageInstance) *int {
	i := slices.Index(r.session.pages, p)
	if p == nil || i < 0 {
		return nil
	}
	return &i
}

func (r *graphRunner) saveEnv(x *run) savedEnv {
	out := savedEnv{Page: r.pageIndex(x.page)}
	if p := r.pluginOf(x); p != nil && x.page == nil {
		out.Plugin = p.id
	}
	base := "params"
	for c := x.env.component; c != nil && c.kind == scopeComponent && x.page != nil; c = c.outer {
		path, in := x.page.instance(c)
		if in == nil {
			break
		}
		base = "props"
		ref := savedInstanceRef{Path: path, Component: in.model.id}
		if props := c.env.added("props"); props != nil {
			ref.Props = saveRoot(props)
		}
		out.Components = slices.Insert(out.Components, 0, ref)
	}
	for e := x.env.extra; e != nil && e.name != base; e = e.outer {
		out.Roots = append(out.Roots, saveRoot(e))
	}
	return out
}

func saveRoot(e *rootValue) savedRoot {
	out := savedRoot{Name: e.name}
	if e.alias != nil {
		out.Form = e.alias.form
		return out
	}
	for _, name := range sortedKeys(e.sensitive) {
		if e.sensitive[name] {
			out.Hidden = append(out.Hidden, name)
		}
	}
	m, isMap := e.value.(pxl.Map)
	switch {
	case e.sensitive[""] || (len(out.Hidden) > 0 && !isMap):
	case len(out.Hidden) > 0:
		shown := pxl.Map{}
		for k, v := range m {
			if !e.sensitive[k] {
				shown[k] = v
			}
		}
		out.Value = saveValue(shown)
	default:
		out.Value = saveValue(e.value)
	}
	return out
}

func (r *graphRunner) saveFrame(f *frame) savedFrame {
	out := savedFrame{Kind: f.kind, Index: f.index, Step: stepName(f.graph, f.step)}
	var v pxl.Value
	switch f.kind {
	case frameGraph:
		v, out.Secret = f.event, f.sensitive
	case frameFlow:
		v, out.Secret = f.params, f.paramsSecret
	case frameItem:
		v, out.Secret = f.item, f.itemSecret
	case frameLane:
	}
	if !out.Secret {
		out.Value = saveValue(v)
	}
	if f.kind == frameGraph || f.kind == frameFlow {
		out.Plugin, out.Graph, out.Records = f.graph.owner.key, f.graph.id, map[string]savedRecord{}
		for id, v := range f.records.values {
			record, _ := v.(pxl.Map)
			if saved := (savedRecord{Output: saveValue(record["output"]), Error: saveValue(record["error"])}); !f.records.sensitive[id] && (saved.Output != nil || saved.Error != nil) {
				out.Records[id] = saved
			}
		}
	}
	if f.exec != nil {
		out.Exec = r.saveExecution(f.graph, f.exec)
	}
	return out
}

func (r *graphRunner) saveExecution(g *graphModel, x *execution) *savedExecution {
	out := &savedExecution{
		Attempts: x.attempts, Again: x.again, Key: x.key, Started: x.started.Milliseconds(), Applied: x.applied, Undo: r.saveChanges(x.undo),
		Input: map[string]any{}, Hidden: sortedKeys(x.sensitive),
	}
	for name, v := range x.input {
		if !x.sensitive[name] {
			out.Input[name] = saveValue(v)
		}
	}
	if b := x.body; b != nil {
		out.Body = &savedBody{Start: stepName(g, b.start), Index: b.index, Secret: b.sensitive}
		for _, v := range b.items {
			if b.sensitive {
				v = nil
			}
			out.Body.Items = append(out.Body.Items, saveValue(v))
		}
		for _, start := range b.lanes {
			out.Body.Lanes = append(out.Body.Lanes, stepName(g, start))
		}
	}
	return out
}

func stepName(g *graphModel, i int) string {
	if i < 0 {
		return ""
	}
	return g.steps[i].id
}

func (r *graphRunner) saveChanges(changes []change) []savedChange {
	var out []savedChange
	for _, c := range changes {
		if name, ok := r.scopeName(c.scope); ok && !c.sensitive {
			out = append(out, savedChange{Scope: name, Path: c.path, Value: saveValue(c.value)})
		}
	}
	return out
}

// innermost is the scope an environment is in.
func innermost(e evalEnv) *scopeState {
	for _, s := range []*scopeState{e.component, e.page, e.plugin} {
		if s != nil {
			return s
		}
	}
	return e.app
}

// scopeName names an open scope: `app`, `plugin/<id>`, `page/<place>` or
// `component/<place>/<path>`; false for one that is closed, or a run's.
func (r *graphRunner) scopeName(s *scopeState) (string, bool) {
	if s == r.session.app {
		return "app", true
	}
	if p := r.session.pluginOfScope(s); p != nil {
		return "plugin/" + p.id, true
	}
	for i, p := range r.session.pages {
		if p.state == s {
			return "page/" + strconv.Itoa(i), true
		}
		if path, in := p.instance(s); in != nil {
			return "component/" + strconv.Itoa(i) + "/" + path, true
		}
	}
	return "", false
}

func (r *graphRunner) scopeNamed(name string) (*scopeState, error) {
	kind, rest, _ := strings.Cut(name, "/")
	place, path, _ := strings.Cut(rest, "/")
	switch kind {
	case "app":
		return r.session.app, nil
	case "plugin":
		if st := r.session.plugins[rest]; st != nil {
			return st, nil
		}
	case "page", "component":
		i, err := strconv.Atoi(place)
		if err != nil || i < 0 || i >= len(r.session.pages) {
			break
		}
		p := r.session.pages[i]
		if kind == "page" {
			return p.state, nil
		}
		if in := p.components[path]; in != nil {
			return in.state, nil
		}
	}
	return nil, errSnapshot("a run names a scope that is not open")
}

// saveValue is a value whose type is not declared, as JSON that says what it
// is: the JSON scalars and lists stand for themselves, and every other value
// is an object with the name of its type.
func saveValue(v pxl.Value) any {
	name := ""
	switch x := v.(type) {
	case pxl.List:
		out := make([]any, len(x))
		for i, e := range x {
			out[i] = saveValue(e)
		}
		return out
	case pxl.Map:
		out := make(map[string]any, len(x))
		for k, e := range x {
			out[k] = saveValue(e)
		}
		return map[string]any{"map": out}
	case decimal.Decimal:
		name = "decimal"
	case pxl.Money:
		name = "money"
	case pxl.Date:
		name = "date"
	case pxl.DateTime:
		name = "dateTime"
	case pxl.Duration:
		name = "duration"
	case pxl.Color:
		name = "color"
	default:
		return jsonOf(v)
	}
	return map[string]any{name: pxl.ToJSON(nil, v)}
}

// errSavedValue does not say what the value was: it may be a person's.
var errSavedValue = errSnapshot("a run holds a value that is not readable")

// loadValue is the inverse of saveValue.
func (r *graphRunner) loadValue(v any) (pxl.Value, error) {
	switch x := v.(type) {
	case nil, bool, string:
		return x, nil
	case json.Number:
		if strings.ContainsAny(x.String(), ".eE") {
			f, err := x.Float64()
			if err != nil {
				return nil, errSavedValue
			}
			return f, nil
		}
		n, err := x.Int64()
		if err != nil {
			return nil, errSavedValue
		}
		return n, nil
	case []any:
		out := make(pxl.List, len(x))
		for i, e := range x {
			item, err := r.loadValue(e)
			if err != nil {
				return nil, err
			}
			out[i] = item
		}
		return out, nil
	case map[string]any:
		return r.loadTagged(x)
	}
	return nil, errSavedValue
}

func (r *graphRunner) loadTagged(x map[string]any) (pxl.Value, error) {
	if len(x) != 1 {
		return nil, errSavedValue
	}
	name := sortedKeys(x)[0]
	if name == "map" {
		fields, ok := x[name].(map[string]any)
		if !ok {
			return nil, errSavedValue
		}
		out := make(pxl.Map, len(fields))
		for k, e := range fields {
			item, err := r.loadValue(e)
			if err != nil {
				return nil, err
			}
			out[k] = item
		}
		return out, nil
	}
	if !slices.Contains([]string{"decimal", "money", "date", "dateTime", "duration", "color"}, name) || x[name] == nil {
		return nil, errSavedValue
	}
	t, err := r.session.rel.app.types.ParseType(name)
	if err != nil {
		return nil, errSavedValue
	}
	v, err := pxl.FromJSON(t, x[name])
	if err != nil {
		return nil, errSavedValue // What the cause says holds the value.
	}
	return v, nil
}

// resume goes on from the snapshot the session was restored from. A graph,
// a step or anything else the release does not have is PLX-4500.
func (r *graphRunner) resume() error {
	data, ok := r.session.parts[partRun]
	if !ok {
		return nil
	}
	doc, err := decodeRuns(data)
	if err != nil {
		return err
	}
	s := r.session
	if doc.Version != runsVersion || doc.ID == "" || doc.Runs < 0 {
		return errSnapshot("the runs are of another format")
	}
	if int64(len(doc.Stack)) > s.rel.limits.Get(limits.ActionQueueLength) {
		return errSnapshot("too many runs wait")
	}
	r.count.id, r.count.runs = doc.ID, doc.Runs
	for _, name := range doc.Loaded {
		r.loaded[name] = true
	}
	for key, until := range doc.Until {
		r.throttled[key] = until
	}
	s.notices = doc.Notices
	if h := doc.Handoff; h != nil {
		page, known := s.rel.page(h.Page)
		if h.Page != "" && !known {
			return errSnapshot("it holds a page the release does not have")
		}
		s.handoff(page)
	}
	for i := range doc.Stack {
		x, err := r.loadRun(&doc.Stack[i])
		if err != nil {
			return err
		}
		if top := i == len(doc.Stack)-1; x.question != nil && !top {
			return errSnapshot("a run that asks is not on top")
		}
		r.stack = append(r.stack, x)
	}
	return nil
}

// decodeRuns reads the one form save writes.
func decodeRuns(data []byte) (savedRuns, error) {
	var doc savedRuns
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.UseNumber()
	dec.DisallowUnknownFields()
	if err := dec.Decode(&doc); err != nil {
		return doc, errSnapshot("the runs are not readable")
	}
	if _, err := dec.Token(); !errors.Is(err, io.EOF) {
		return doc, errSnapshot("something follows the runs")
	}
	again, err := encodeRuns(doc)
	if err != nil || !bytes.Equal(again, data) {
		return doc, errSnapshot("the runs are not in the form this runtime writes")
	}
	return doc, nil
}

func (r *graphRunner) loadRun(saved *savedRun) (*run, error) {
	x := &run{
		number: saved.Number, trigger: saved.Trigger, detached: saved.Detached, secret: saved.Secret, executed: saved.Executed, traced: saved.Traced,
		started: time.UnixMilli(saved.Started).In(r.session.host.Now().Location()), elapsed: duration(saved.Elapsed), question: saved.Question,
	}
	if saved.Executed < 0 || saved.Elapsed < 0 || saved.Traced < 0 || len(saved.Frames) == 0 || saved.Frames[0].Kind != frameGraph {
		return nil, errSnapshot("a run is not whole")
	}
	if err := r.loadEnv(x, saved.Env); err != nil {
		return nil, err
	}
	g, err := r.graphNamed(saved.Frames[0])
	if err != nil {
		return nil, err
	}
	if err := x.openVariables(g, saved.Vars); err != nil {
		return nil, err
	}
	if err := r.loadFrames(x, saved.Frames); err != nil {
		return nil, err
	}
	if x.undo, err = r.loadChanges(saved.Undo); err != nil {
		return nil, err
	}
	if x.forms, err = r.loadForms(saved.Forms); err != nil {
		return nil, err
	}
	if err := r.loadWait(x, saved.Wait); err != nil {
		return nil, err
	}
	return x, r.loadHandled(x, saved.Handles)
}

// loadFrames reads the paths a run is in. Every one but the last is at a
// step that runs the next one.
func (r *graphRunner) loadFrames(x *run, saved []savedFrame) error {
	for i := range saved {
		f, err := r.loadFrame(x, &saved[i])
		if err != nil {
			return err
		}
		if inner := f.exec != nil && f.exec.body != nil; inner == (i == len(saved)-1) {
			return errSnapshot("a run is not whole")
		}
		x.frames = append(x.frames, f)
	}
	return nil
}

func (r *graphRunner) loadForms(saved []savedFormRef) ([]formRef, error) {
	var out []formRef
	for _, ref := range saved {
		scope, err := r.scopeNamed(ref.Scope)
		if err != nil {
			return nil, err
		}
		form := scope.form(ref.Form)
		if form == nil {
			return nil, errSnapshot("a run names a form the release does not have")
		}
		out = append(out, formRef{scope: scope, form: form})
	}
	return out, nil
}

func (r *graphRunner) loadWait(x *run, saved *savedWait) error {
	if (x.question != nil || saved != nil) && x.top().exec == nil || x.question != nil && saved != nil {
		return errSnapshot("a run waits without a step")
	}
	if saved == nil {
		return nil
	}
	value, err := r.loadValue(saved.Value)
	if err != nil {
		return err
	}
	x.wait = &pageWait{over: saved.Over, value: value}
	switch {
	case saved.Over:
	case saved.Page >= 0 && saved.Page < len(r.session.pages):
		x.wait.page = r.session.pages[saved.Page]
	case saved.Page != -1 || r.session.handedOff == nil:
		return errSnapshot("a run waits for a page that is not open")
	}
	return nil
}

func (r *graphRunner) loadHandled(x *run, saved *savedHandledRun) error {
	if saved == nil {
		return nil
	}
	kind, ok := errorKinds[saved.Kind]
	code := plxerr.Code(saved.Code) //nolint:gosec // Looked up below.
	if _, known := plxerr.Lookup(code); !ok || !known || int(code) != saved.Code || saved.Owner < ownerPage || saved.Owner > ownerApp {
		return errSnapshot("a run handles an error that does not exist")
	}
	x.handles = &handledFailure{
		failure: &runFailure{kind: kind, code: code, message: saved.Message, own: saved.Own, status: saved.Status, messageKey: saved.Key}, owner: saved.Owner,
	}
	if saved.Page != nil {
		if *saved.Page < 0 || *saved.Page >= len(r.session.pages) {
			return errSnapshot("a run is of a page that is not open")
		}
		x.handles.page = r.session.pages[*saved.Page]
	}
	if saved.Plugin != "" {
		if x.handles.plugin = r.session.rel.pluginByID(saved.Plugin); x.handles.plugin == nil {
			return errSnapshot("a run is of a plugin the release does not have")
		}
	}
	return nil
}

// loadEnv finds the page and the plugin of a run, and opens the components
// it runs in: the view gives them their props again when it shows them.
func (r *graphRunner) loadEnv(x *run, saved savedEnv) error {
	s := r.session
	switch {
	case saved.Page != nil:
		if *saved.Page < 0 || *saved.Page >= len(s.pages) {
			return errSnapshot("a run is of a page that is not open")
		}
		x.page = s.pages[*saved.Page]
		x.env = x.page.state.view()
	case saved.Plugin != "":
		p := s.rel.pluginByID(saved.Plugin)
		if p == nil {
			return errSnapshot("a run is of a plugin the release does not have")
		}
		st, err := s.pluginState(p, nil)
		if err != nil {
			return err
		}
		x.env = st.view()
	default:
		x.env = s.app.view()
	}
	for _, ref := range saved.Components {
		if x.page == nil {
			return errSnapshot("a run is of a component without a page")
		}
		model, ok := x.page.model.plugin.component(ref.Component)
		if !ok {
			return errSnapshot("a run is of a component the release does not have")
		}
		props, err := r.loadRoot(ref.Props)
		if err != nil {
			return err
		}
		values, _ := props.value.(pxl.Map)
		st, err := x.page.component(ref.Path, model, x.env, values, props.sensitive)
		if err != nil {
			return err
		}
		x.env = st.view()
	}
	for _, root := range slices.Backward(saved.Roots) {
		if root.Form != "" {
			before := x.env.extra
			if x.env = x.env.withForm(root.Form); x.env.extra == before {
				return errSnapshot("a run names a form the release does not have")
			}
			continue
		}
		e, err := r.loadRoot(root)
		if err != nil {
			return err
		}
		x.env = x.env.withSensitive(e.name, e.value, e.sensitive)
	}
	return nil
}

func (r *graphRunner) loadRoot(saved savedRoot) (rootValue, error) {
	v, err := r.loadValue(saved.Value)
	out := rootValue{name: saved.Name, value: v}
	for _, name := range saved.Hidden {
		if out.sensitive == nil {
			out.sensitive = map[string]bool{}
		}
		out.sensitive[name] = true
		if m, ok := v.(pxl.Map); ok && name != "" {
			m[name] = nil
		}
	}
	return out, err
}

func (r *graphRunner) graphNamed(saved savedFrame) (*graphModel, error) {
	owner := &r.session.rel.app.ownerModel
	if saved.Plugin != "" {
		p, ok := r.session.rel.plugin(saved.Plugin)
		if !ok {
			return nil, errSnapshot("a run is of a plugin the release does not have")
		}
		owner = &p.ownerModel
	}
	g, ok := owner.graphs[saved.Graph]
	if !ok {
		return nil, errSnapshot("a run is of a graph the release does not have")
	}
	return g, nil
}

func stepNamed(g *graphModel, name string) (int, error) {
	if name == "" {
		return -1, nil
	}
	i := slices.IndexFunc(g.steps, func(s *stepModel) bool { return s.id == name })
	if i < 0 {
		return -1, errSnapshot("a run is at a step the release does not have")
	}
	return i, nil
}

func (r *graphRunner) loadFrame(x *run, saved *savedFrame) (*frame, error) {
	v, err := r.loadValue(saved.Value)
	if err != nil {
		return nil, err
	}
	var f *frame
	switch inside := len(x.frames) > 0; {
	case saved.Kind == frameGraph && !inside:
		g, err := r.graphNamed(*saved)
		if err != nil {
			return nil, err
		}
		f = graphFrame(g, x.env, v, saved.Secret)
	case saved.Kind == frameFlow && inside:
		g, err := r.graphNamed(*saved)
		if err != nil {
			return nil, err
		}
		plugin, _ := r.session.rel.plugin(saved.Plugin)
		env, err := r.flowEnv(x, x.top(), g, plugin)
		if err != nil {
			return nil, err
		}
		f = flowFrame(g, env, v, saved.Secret)
	case saved.Kind == frameItem && inside:
		f = x.top().itemFrame(-1, v, saved.Index, saved.Secret)
	case saved.Kind == frameLane && inside:
		f = x.top().inner(frameLane, -1)
	default:
		return nil, errSnapshot("a run is not whole")
	}
	if f.step, err = stepNamed(f.graph, saved.Step); err != nil {
		return nil, err
	}
	return f, r.fillFrame(f, saved)
}

func (r *graphRunner) fillFrame(f *frame, saved *savedFrame) error {
	for id, record := range saved.Records {
		if i, err := stepNamed(f.graph, id); err != nil || i < 0 {
			return errSnapshot("a run has the output of a step the release does not have")
		}
		output, err := r.loadValue(record.Output)
		if err != nil {
			return err
		}
		failed, err := r.loadValue(record.Error)
		if err != nil {
			return err
		}
		f.records.values[id] = pxl.Map{"output": output, "error": failed}
	}
	if saved.Exec == nil {
		return nil
	}
	if f.step < 0 || f.current().onChannel() == nil {
		return errSnapshot("a run is at a step that does not run")
	}
	x, err := r.loadExecution(f.graph, saved.Exec)
	f.exec = x
	return err
}

func (r *graphRunner) loadExecution(g *graphModel, saved *savedExecution) (*execution, error) {
	out := &execution{
		attempts: saved.Attempts, again: saved.Again, key: saved.Key, started: duration(saved.Started), applied: saved.Applied,
		input: pxl.Map{}, sensitive: map[string]bool{},
	}
	for name, v := range saved.Input {
		value, err := r.loadValue(v)
		if err != nil {
			return nil, err
		}
		out.input[name] = value
	}
	for _, name := range saved.Hidden {
		out.sensitive[name] = true
		out.input[name] = nil
	}
	var err error
	if out.undo, err = r.loadChanges(saved.Undo); err != nil {
		return nil, err
	}
	b := saved.Body
	if b == nil {
		return out, nil
	}
	out.body = &stepBody{index: b.Index, sensitive: b.Secret}
	if out.body.start, err = stepNamed(g, b.Start); err != nil {
		return nil, err
	}
	for _, v := range b.Items {
		item, err := r.loadValue(v)
		if err != nil {
			return nil, err
		}
		out.body.items = append(out.body.items, item)
	}
	for _, name := range b.Lanes {
		start, err := stepNamed(g, name)
		if err != nil {
			return nil, err
		}
		out.body.lanes = append(out.body.lanes, start)
	}
	return out, nil
}

func (r *graphRunner) loadChanges(saved []savedChange) ([]change, error) {
	var out []change
	for _, c := range saved {
		scope, err := r.scopeNamed(c.Scope)
		if err != nil {
			return nil, err
		}
		v, err := r.loadValue(c.Value)
		if err != nil {
			return nil, err
		}
		out = append(out, change{scope: scope, path: c.Path, value: v})
	}
	return out, nil
}
