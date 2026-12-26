// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Control says what the control document of the environment has switched off
// at the moment of the reply (REL-060, CHN-024).
type Control interface {
	AppKilled() bool
	// Kills reports whether a kill switch names a target: a plugin or a
	// function by its key or name, anything else by its ID.
	Kills(scope controldoc.Scope, target string) bool
}

func (s *Session) killed(scope controldoc.Scope, target string) bool {
	return s.control != nil && s.control.Kills(scope, target)
}

// pageOff says whether a page or its plugin is switched off.
func (s *Session) pageOff(p *pageModel) bool {
	return p != nil && (s.killed(controldoc.ScopePlugin, p.plugin.key) || s.killed(controldoc.ScopePage, p.id))
}

// graphOff says whether a graph may not run: it is switched off itself, or
// the plugin or the page it belongs to is.
func (s *Session) graphOff(g *graphModel) bool {
	return s.killed(controldoc.ScopeActionGraph, g.id) ||
		g.owner != nil && g.owner.key != "" && s.killed(controldoc.ScopePlugin, g.owner.key) ||
		g.page != "" && s.killed(controldoc.ScopePage, g.page)
}

func graphOffFailure(g *graphModel) *runFailure {
	return fail(plxerr.ActionGraphSwitchedOff, "the action graph %s is switched off", g.id)
}

// switchedOff reports a graph that does not start, and tells the person when
// they asked for it: a choice that does nothing would look like a fault. The
// graphs of a page that is switched off itself go without a word, for the
// page says so.
func (r *graphRunner) switchedOff(p pending) {
	s, g := r.session, p.handler.graph
	if !s.killed(controldoc.ScopeActionGraph, g.id) {
		return
	}
	s.report(graphOffFailure(g).report(nil))
	if p.trigger == triggerEvent {
		s.addNotice(s.text(textSwitchedOff), false)
	}
}

// evict ends what was switched off since the last reply (CHN-024): the page
// on top, whose place the runtime's own page takes, and the runs of graphs
// that may not go on. It says whether there was anything. A page further
// down is looked at when it comes to the top.
func (r *graphRunner) evict(ctx context.Context) bool {
	s, found := r.session, false
	if top := s.top(); top != nil && s.handedOff == nil && s.pageOff(top.model) {
		r.begin()
		r.closePage(top, nil, nil, false)
		s.handoff(top.model)
		found = true
	}
	for _, x := range slices.Clone(r.stack) {
		at := slices.IndexFunc(x.frames, func(f *frame) bool { return s.graphOff(f.graph) })
		if at < 0 || !slices.Contains(r.stack, x) {
			continue
		}
		s.report(graphOffFailure(x.frames[at].graph).report(nil))
		s.addNotice(s.text(textSwitchedOff), false)
		r.cancel(x)
		found = true
	}
	if found {
		r.begin()
		r.drive(ctx)
	}
	return found
}
