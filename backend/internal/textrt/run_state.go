// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// What starts a run, by the names the device's traces have.
const (
	triggerEvent     = "event"
	triggerGuard     = "guard"
	triggerLifecycle = "lifecycle"
	triggerWatch     = "watch"
	triggerData      = "data"
	triggerError     = "error"
	triggerValidator = "validator"
)

func sortedKeys[V any](m map[string]V) []string { return slices.Sorted(maps.Keys(m)) }

func statePath(c *actionCall) (string, error) {
	path, ok := c.input["path"].(string)
	if !ok {
		return "", fail(plxerr.ActionValueInvalid, "the state path is not a string")
	}
	return path, nil
}

func runSetState(_ context.Context, c *actionCall) (actionResult, error) {
	path, err := statePath(c)
	if err != nil {
		return actionResult{}, err
	}
	return actionResult{}, c.env.write(path, c.input["value"], c.sensitive["value"])
}

func runPatchState(ctx context.Context, c *actionCall) (actionResult, error) {
	path, err := statePath(c)
	if err != nil {
		return actionResult{}, err
	}
	fields, ok := c.input["patch"].(pxl.Map)
	if !ok {
		return actionResult{}, fail(plxerr.ActionValueInvalid, "patchState: patch is not an object")
	}
	if c.input["optimistic"] == true {
		// The patch is undone when the run fails (ACT-007).
		at, err := stepOf(ctx)
		if err != nil {
			return actionResult{}, err
		}
		was, err := c.env.remember(path)
		if err != nil {
			return actionResult{}, err
		}
		at.run.undo = append(at.run.undo, was)
	}
	return actionResult{}, c.env.patch(path, fields, c.sensitive["patch"])
}

func runResetState(_ context.Context, c *actionCall) (actionResult, error) {
	path, err := statePath(c)
	if err != nil {
		return actionResult{}, err
	}
	return actionResult{}, c.env.reset(path)
}

// remember reads what is at a state path before it is changed.
func (e evalEnv) remember(path string) (change, error) {
	s, name, err := e.target(path)
	if err != nil {
		return change{}, err
	}
	parts := strings.Split(name, ".")
	return change{scope: s, path: name, value: valueAt(s.values, parts), sensitive: s.sensitivePath(parts)}, nil
}

// revert writes changes back, the newest first. A value that cannot be
// written back stays: the error of the step is what the run reports.
func revert(changes []change) {
	for _, c := range slices.Backward(changes) {
		parts := strings.Split(c.path, ".")
		if f := c.scope.form(parts[0]); f != nil {
			_ = c.scope.writeForm(f, parts[1:], c.value, c.sensitive)
			continue
		}
		_ = c.scope.write(c.path, c.value, c.sensitive)
	}
}

// triggerOwner is a document with triggers: the app, a plugin or a page.
type triggerOwner struct {
	triggers []*triggerModel
	env      evalEnv
	page     *pageInstance
	// scopes are those it sees, the nearest first.
	scopes []*scopeState
}

func (r *graphRunner) appOwner() triggerOwner {
	s := r.session
	env := s.app.view()
	return triggerOwner{triggers: s.rel.app.triggers, env: env, scopes: []*scopeState{s.app}}
}

func (r *graphRunner) pluginOwner(p *pluginModel) triggerOwner {
	st := r.session.plugins[p.id]
	return triggerOwner{triggers: p.triggers, env: st.view(), scopes: []*scopeState{st, r.session.app}}
}

func pageOwner(p *pageInstance) triggerOwner {
	return triggerOwner{
		triggers: p.model.triggers, env: p.state.view(), page: p, scopes: []*scopeState{p.state, p.state.env.plugin, p.state.env.app},
	}
}

func (s *Session) pluginOfScope(st *scopeState) *pluginModel {
	for _, p := range s.rel.plugins {
		if s.plugins[p.id] == st {
			return p
		}
	}
	return nil
}

// scopes are the open scopes whose changes triggers watch, and owners the
// documents that watch them, both in the order they were opened.
func (r *graphRunner) scopes() (scopes []*scopeState, owners []triggerOwner) {
	s := r.session
	scopes, owners = append(scopes, s.app), append(owners, r.appOwner())
	for _, p := range s.rel.plugins {
		if st := s.plugins[p.id]; st != nil {
			scopes, owners = append(scopes, st), append(owners, r.pluginOwner(p))
		}
	}
	for _, p := range s.pages {
		scopes, owners = append(scopes, p.state), append(owners, pageOwner(p))
		for _, c := range p.components {
			c.state.changes = nil // Nothing watches a component.
		}
	}
	return scopes, owners
}

// changed says whether there is anything for a trigger, which is rare enough
// after a step to be asked first.
func (r *graphRunner) changed() bool {
	s := r.session
	dirty := func(x *scopeState) bool { return len(x.changes) > 0 || len(x.loads) > 0 }
	if dirty(s.app) || slices.ContainsFunc(s.pages, func(p *pageInstance) bool { return dirty(p.state) }) {
		return true
	}
	for _, x := range s.plugins {
		if dirty(x) {
			return true
		}
	}
	return false
}

// collect gives the handlers of the triggers that watch what has changed
// since the last call (ACT-002). Timers, the app's lifecycle, pushes and
// host events do not exist on a text channel, so their triggers never fire.
func (r *graphRunner) collect() []pending {
	if !r.changed() {
		return nil
	}
	var out []pending
	scopes, owners := r.scopes()
	for _, s := range scopes {
		for _, c := range s.takeChanges() {
			name, _, _ := strings.Cut(strings.TrimPrefix(c.path, string(s.kind)+"."), ".")
			for _, o := range owners {
				if slices.Contains(o.scopes, s) {
					out = append(out, o.watching(fbs.TriggerKindStateChange, c.path, c.next, s.sensitivePath([]string{name}), triggerWatch)...)
				}
			}
		}
		for _, name := range s.takeLoads() {
			out = append(out, loaded(s, name, owners)...)
		}
	}
	return out
}

// loaded gives the handlers for the end of a load. A document hears only the
// source its own scope has under that name.
func loaded(s *scopeState, name string, owners []triggerOwner) []pending {
	envelope, ok := s.data[name].(pxl.Map)
	if !ok || envelope["loading"] == true {
		return nil
	}
	kind, payload := fbs.TriggerKindDataLoaded, envelope["value"]
	if envelope["error"] != nil {
		kind, payload = fbs.TriggerKindDataFailed, envelope["error"]
	}
	secret := s.view().sensitivePath([]string{"data", name, "value"})
	var out []pending
	for _, o := range owners {
		at := slices.IndexFunc(o.scopes, func(x *scopeState) bool { _, has := x.data[name]; return has })
		if at >= 0 && o.scopes[at] == s {
			out = append(out, o.watching(kind, name, payload, secret, triggerData)...)
		}
	}
	return out
}

func (o triggerOwner) watching(kind fbs.TriggerKind, name string, event pxl.Value, sensitive bool, trigger string) []pending {
	var out []pending
	for _, t := range o.triggers {
		if t.kind == kind && t.name == name {
			out = append(out, pending{handler: t.handler, env: o.env, page: o.page, event: event, sensitive: sensitive, trigger: trigger})
		}
	}
	return out
}

// takeLoads returns the sources that setData was called for since the last
// call, each once.
func (s *scopeState) takeLoads() []string {
	out := s.loads
	s.loads = nil
	slices.Sort(out)
	return slices.Compact(out)
}
