// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// The actions that run other steps, which the runner does itself.
const (
	actionForEach  = "forEach"
	actionParallel = "parallel"
	actionCallFlow = "callFlow"
)

// structural prepares what those actions run.
var structural = map[string]func(r *graphRunner, x *run, f *frame, c *actionCall) (*stepBody, error){
	actionForEach: beginForEach, actionParallel: beginParallel, actionCallFlow: beginFlow,
}

// beginForEach runs the branch `body` once per item, in order (ACT-005).
func beginForEach(r *graphRunner, _ *run, _ *frame, c *actionCall) (*stepBody, error) {
	items, ok := c.input["items"].(pxl.List)
	if !ok {
		return nil, fail(plxerr.ActionValueInvalid, "forEach: items is not a list")
	}
	if limit := r.session.rel.limits.Get(limits.ActionForEachItems); int64(len(items)) > limit {
		return nil, fail(plxerr.ForEachLimitExceeded, "forEach has %d items, above %d", len(items), limit)
	}
	start := c.step.branch("body")
	if start < 0 {
		items = nil
	}
	return &stepBody{start: start, items: items, sensitive: c.sensitive["items"]}, nil
}

// beginParallel runs its lanes one after another and joins them. The first
// error or stop ends the lanes that are left, as it cancels them on a device.
func beginParallel(_ *graphRunner, _ *run, _ *frame, c *actionCall) (*stepBody, error) {
	names, ok := c.input["lanes"].(pxl.List)
	if !ok {
		return nil, fail(plxerr.ActionValueInvalid, "parallel: lanes is not a list")
	}
	out := &stepBody{start: -1}
	for _, x := range names {
		name, _ := x.(string)
		if start := c.step.branch(name); start >= 0 {
			out.lanes = append(out.lanes, start)
		}
	}
	return out, nil
}

// beginFlow runs a flow of the graph's plugin by its key, or an exported
// one of another as `<plugin>/<flow>` (ACT-061).
func beginFlow(r *graphRunner, x *run, f *frame, c *actionCall) (*stepBody, error) {
	name, ok := c.input["flow"].(string)
	if !ok {
		return nil, fail(plxerr.ActionValueInvalid, "callFlow: flow is not a name")
	}
	flow, plugin := r.flow(x, f, name)
	if flow == nil {
		return nil, fail(plxerr.FlowNotFound, "the active release holds no flow %q", name)
	}
	params, ok := c.input["input"].(pxl.Map)
	if !ok {
		params = pxl.Map{}
	}
	env, err := r.flowEnv(x, f, flow, plugin)
	if err != nil {
		return nil, err
	}
	out := &stepBody{start: -1}
	if len(flow.steps) > 0 {
		out.flow = flowFrame(flow, env, params, c.sensitive["input"])
	}
	return out, nil
}

func (r *graphRunner) flow(x *run, f *frame, name string) (*graphModel, *pluginModel) {
	owner, plugin := f.graph.owner, r.owner(x, f.graph)
	other, key, foreign := strings.Cut(name, "/")
	if foreign {
		p, ok := r.session.rel.plugin(other)
		if !ok {
			return nil, nil
		}
		owner, plugin = &p.ownerModel, p
	} else {
		key = name
	}
	for _, g := range owner.graphs {
		if g.key == key && g.page == "" && (g.exported || owner == f.graph.owner) {
			return g, plugin
		}
	}
	return nil, nil
}

// flowEnv is what a flow sees: the scopes of its own plugin and of the page
// the run belongs to, never the component or the rows of the caller.
func (r *graphRunner) flowEnv(x *run, f *frame, flow *graphModel, plugin *pluginModel) (evalEnv, error) {
	env := x.env
	env.owner, env.component, env.extra = flow.owner, nil, nil
	if plugin == nil || flow.owner == f.graph.owner {
		env.plugin = f.env.plugin
		return env, nil
	}
	st, err := r.session.pluginState(plugin, nil)
	if err != nil {
		return env, err
	}
	env.plugin = st
	if x.page != nil && x.page.model.plugin != plugin {
		env.page = nil
	}
	return env, nil
}

// controlHandlers are the actions that need nothing outside the session.
func controlHandlers() map[string]actionHandler {
	out := map[string]actionHandler{}
	for name, run := range map[string]func(context.Context, *actionCall) (actionResult, error){
		actionForEach: runsInEngine, actionParallel: runsInEngine, actionCallFlow: runsInEngine,
		"condition": runCondition, "switch": runSwitch, "stop": runStop, "delay": runDelay, "emitEvent": runEmitEvent,
		"setState": runSetState, "patchState": runPatchState, "resetState": runResetState,
		"validateForm": runValidateForm, "submitForm": runSubmitForm, "resetForm": runResetForm,
		"navigate": runNavigate, "pop": runPop, "openDialog": runPresent, "openBottomSheet": runPresent,
		"switchTab": runSwitchTab, "setLocale": runSetLocale, "logout": runLogout,
		"showSnackbar": runMessage, "showToast": runMessage, "announce": runMessage, "trackEvent": runTrackEvent,
	} {
		out[name] = actionHandler{run: run}
	}
	return out
}

// runsInEngine stands for the structural actions in the table; the runner
// never calls it.
func runsInEngine(_ context.Context, c *actionCall) (actionResult, error) {
	return actionResult{}, fail(plxerr.ActionsNotAvailable, "action %s runs in the runner", c.action.Name)
}

func runCondition(_ context.Context, c *actionCall) (actionResult, error) {
	when, ok := c.input["when"].(bool)
	switch {
	case !ok:
		return actionResult{}, fail(plxerr.ActionValueInvalid, "condition: when is not a bool")
	case when:
		return actionResult{branch: "then"}, nil
	default:
		return actionResult{branch: "else"}, nil
	}
}

func runSwitch(_ context.Context, c *actionCall) (actionResult, error) {
	value, ok := c.input["value"].(string)
	cases, list := c.input["cases"].(pxl.List)
	switch {
	case !ok || !list:
		return actionResult{}, fail(plxerr.ActionValueInvalid, "switch: value or cases invalid")
	case slices.ContainsFunc(cases, func(x pxl.Value) bool { return x == value }):
		return actionResult{branch: value}, nil
	default:
		return actionResult{branch: "default"}, nil
	}
}

// runStop ends the graph with a result, or fails it with the developer's
// own error.
func runStop(_ context.Context, c *actionCall) (actionResult, error) {
	text, failed := c.input["error"].(string)
	switch {
	case failed && c.sensitive["error"]:
		return actionResult{}, fail(plxerr.ActionCustomError, "stop: "+Redacted)
	case failed:
		return actionResult{}, fail(plxerr.ActionCustomError, "stop: %s", text)
	default:
		return actionResult{output: c.input["result"], sensitive: c.sensitive["result"], stop: true}, nil
	}
}

// runDelay waits when the reply has the time for it. A longer wait is left
// out: a person looks at a screen that does not come, not at a pause.
func runDelay(ctx context.Context, c *actionCall) (actionResult, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	var d time.Duration
	switch x := c.input["duration"].(type) {
	case pxl.Duration:
		d = duration(int64(x))
	case int64:
		d = duration(x)
	default:
		d = -1
	}
	if d < 0 {
		return actionResult{}, fail(plxerr.ActionValueInvalid, "delay: duration is not a duration")
	}
	if end, bounded := ctx.Deadline(); bounded && time.Until(end) < d {
		at.note = "the wait is longer than the reply may take, so it was left out"
		return actionResult{}, nil
	}
	return actionResult{}, at.runner.o.sleep(ctx, d)
}

// runEmitEvent runs the handler that the component's node has for one of its
// events (SCH-030), after this step.
func runEmitEvent(ctx context.Context, c *actionCall) (actionResult, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	name, ok := c.input["event"].(string)
	inner := at.run.env.component
	if !ok || inner == nil || at.run.page == nil {
		return actionResult{}, fail(plxerr.ActionValueInvalid, "emitEvent runs only in a component handler")
	}
	h, env := at.run.page.emitter(inner, name)
	if h != nil {
		at.fired = append(at.fired, pending{
			handler: h, env: env, page: at.run.page, event: c.input["payload"], sensitive: c.sensitive["payload"], trigger: triggerEvent,
		})
	}
	return actionResult{}, nil
}

// emitter finds the handler of a component's event, and what it sees: a
// declared event's index is the event ID on the component's node, which is
// the last one the component's path names.
func (p *pageInstance) emitter(inner *scopeState, event string) (*handlerModel, evalEnv) {
	path, in := p.instance(inner)
	if in == nil {
		return nil, evalEnv{}
	}
	id := slices.Index(in.model.events, event)
	nodes, env := p.model.nodes, inner.view()
	env.component, env.owner = nil, &p.model.plugin.ownerModel
	if inner.outer != nil && inner.outer.kind == scopeComponent {
		_, outer := p.instance(inner.outer)
		if outer == nil {
			return nil, evalEnv{}
		}
		nodes, env.component, env.owner = outer.model.nodes, inner.outer, outer.model.owner
	}
	if env.extra != nil {
		env.extra = env.extra.outer // Without the component's props.
	}
	var node *nodeModel
	last := -1
	for _, n := range nodes {
		if at := strings.LastIndex(path, n.id); n.component == in.model.id && at > last {
			node, last = n, at
		}
	}
	if node == nil || id < 0 {
		return nil, evalEnv{}
	}
	for _, h := range node.handlers {
		if int(h.event) == id {
			return h, env
		}
	}
	return nil, evalEnv{}
}

// instance finds the open component a scope belongs to.
func (p *pageInstance) instance(s *scopeState) (string, *componentInstance) {
	for path, in := range p.components {
		if in.state == s {
			return path, in
		}
	}
	return "", nil
}
