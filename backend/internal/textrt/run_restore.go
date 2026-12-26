// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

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
		s.handedOff.killed = s.handedOff.killed || h.Killed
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

// loadEnv finds what a run sees: its page or plugin, the components around
// it and the roots of its place.
func (r *graphRunner) loadEnv(x *run, saved savedEnv) error {
	if err := r.loadOwner(x, saved); err != nil {
		return err
	}
	for _, ref := range saved.Components {
		if err := r.loadComponent(x, ref); err != nil {
			return err
		}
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

func (r *graphRunner) loadOwner(x *run, saved savedEnv) error {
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
	return nil
}

// loadComponent opens a component a run is in: the view gives it its props
// again when it shows it.
func (r *graphRunner) loadComponent(x *run, saved savedInstanceRef) error {
	if x.page == nil {
		return errSnapshot("a run is of a component without a page")
	}
	model, ok := x.page.model.plugin.component(saved.Component)
	if !ok {
		return errSnapshot("a run is of a component the release does not have")
	}
	props, err := r.loadRoot(saved.Props)
	if err != nil {
		return err
	}
	values, _ := props.value.(pxl.Map)
	st, err := x.page.component(saved.Path, model, x.env, values, props.sensitive)
	if err != nil {
		return err
	}
	x.env = st.view()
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
