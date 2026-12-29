// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"encoding/json"
	"fmt"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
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
	Page   string `json:"page,omitempty"`
	Killed bool   `json:"killed,omitempty"`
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
		doc.Handoff = &savedHandoff{Killed: s.handedOff.killed}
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
