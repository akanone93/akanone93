// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"fmt"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// handoffState is the runtime's own page: it says that the content is
// available in the app (CHN-008).
type handoffState struct {
	// target is the page the person asked for, nil for one that the release
	// does not have on this channel.
	target *pageModel
	// killed says that a kill switch took the page away, in the app too
	// (CHN-024).
	killed bool
}

// handoff shows the runtime's own page on top of the stack.
func (s *Session) handoff(target *pageModel) {
	s.handedOff = &handoffState{target: target, killed: s.pageOff(target)}
}

// sendAppLinkAction is the name of the handler that sends the app's link by
// SMS, and hostLogoutAction that of the handler that is told of a logout.
// They are not actions of the registry.
const (
	sendAppLinkAction = "sendAppLink"
	hostLogoutAction  = "logout.host"
)

// offersAppLink says whether the runtime's own page has the option that
// sends the link: the app has one, and is more than its text channel.
func (s *Session) offersAppLink() bool {
	c := s.rel.app.channel
	return s.handedOff != nil && !s.handedOff.killed && c != nil && !c.textOnly && c.appLink != "" && s.handlers[sendAppLinkAction].run != nil
}

// sendAppLink is what that option does. A failure is reported and said in a
// line of the next screen.
func (s *Session) sendAppLink(ctx context.Context) {
	if !s.offersAppLink() {
		return
	}
	c := &actionCall{
		session: s, action: &registry.Action{Name: sendAppLinkAction}, step: &stepModel{id: sendAppLinkAction, next: -1, onSuccess: -1, onError: -1},
		env: s.app.view(), input: pxl.Map{}, key: s.host.NewID(), raw: func(string) *valueModel { return nil },
	}
	if s.handedOff.target != nil {
		c.plugin = s.handedOff.target.plugin
	}
	if _, err := s.handlers[sendAppLinkAction].run(ctx, c); err != nil {
		e := failureOf(err)
		s.report(e.report(nil))
		s.addNotice(s.runtimeText(e.kind), false)
		return
	}
	s.addNotice(s.text(textLinkSent), false)
}

// navigationMode is a member of NavigationMode.
type navigationMode string

const (
	navigatePush         navigationMode = "push"
	navigateReplace      navigationMode = "replace"
	navigatePopUntil     navigationMode = "popUntil"
	navigateClearAndPush navigationMode = "clearAndPush"
)

// destination is where a navigation goes.
type destination struct {
	page      *pageModel
	params    pxl.Map
	sensitive map[string]bool
	mode      navigationMode
	// by is the run that navigates. The step that closes its own page still
	// ends; the run has no other step after it (ACT-004).
	by *run
	// presents says that the run waits for the page.
	presents bool
}

// goTo opens the page of a destination when its guards let it, and the
// runtime's own page otherwise. Parameters that do not fit are an error,
// which changes nothing.
func (r *graphRunner) goTo(ctx context.Context, d destination) (*pageInstance, error) {
	s := r.session
	to, refused, err := r.admitted(ctx, d)
	if err != nil {
		return nil, err
	}
	var in *pageInstance
	if refused == nil {
		if in, err = s.push(to.page, to.params, to.sensitive); err != nil {
			return nil, err
		}
	}
	covered := r.shown(in)
	if s.handedOff != nil {
		s.handedOff = nil
		r.settle(nil, nil, false)
	}
	if refused != nil {
		s.handoff(refused.target)
	}
	r.closeFor(d, in)
	var events []pending
	if covered != nil && r.present(covered) {
		events = append(events, lifecycle(covered, fbs.LifecycleEventLeave)...)
	}
	if in != nil {
		r.fill(ctx, in)
		events = append(events, lifecycle(in, fbs.LifecycleEventInit)...)
		events = append(events, lifecycle(in, fbs.LifecycleEventEnter)...)
		events = append(events, r.collect()...)
	}
	if d.presents {
		r.now(events)
	} else {
		r.later(events)
	}
	return in, nil
}

// shown is the page the person sees, besides one that was just opened; nil
// when it is the runtime's own.
func (r *graphRunner) shown(but *pageInstance) *pageInstance {
	pages := r.session.pages
	if but != nil {
		pages = pages[:len(pages)-1]
	}
	if len(pages) == 0 || r.session.handedOff != nil {
		return nil
	}
	return pages[len(pages)-1]
}

// closeFor closes the pages a navigation replaces or clears.
func (r *graphRunner) closeFor(d destination, opened *pageInstance) {
	pages := r.session.pages
	below := len(pages)
	if opened != nil {
		below--
	}
	var gone []*pageInstance
	switch {
	case d.mode == navigateClearAndPush:
		gone = slices.Clone(pages[:below])
	case d.mode == navigateReplace && below > 0:
		gone = []*pageInstance{pages[below-1]}
	}
	for _, p := range slices.Backward(gone) {
		r.closePage(p, d.by, nil, false)
	}
}

// fill asks for the data of a page that was just opened, and for that of its
// plugin and the app when it is the first one.
func (r *graphRunner) fill(ctx context.Context, in *pageInstance) {
	s := r.session
	if s.loader == nil {
		return
	}
	plugin := in.model.plugin
	for _, x := range []struct {
		name  string
		scope *scopeState
	}{{"app", s.app}, {plugin.id, s.plugins[plugin.id]}} {
		if !r.loaded[x.name] {
			r.loaded[x.name] = true
			s.loader.load(ctx, x.scope)
		}
	}
	s.loader.load(ctx, in.state)
}

// lifecycle gives the handler of a page's lifecycle event.
func lifecycle(p *pageInstance, event fbs.LifecycleEvent) []pending {
	for _, h := range p.model.lifecycle {
		if h.event == uint32(event) { //nolint:gosec // An enum of five members.
			return []pending{{handler: h, env: p.state.view(), page: p, trigger: triggerLifecycle}}
		}
	}
	return nil
}

// closePage takes a page off the stack: the run that opened it gets what the
// page returned, the page's other runs end with it (ACT-004), and its
// onDispose runs next.
func (r *graphRunner) closePage(p *pageInstance, by *run, result pxl.Value, sensitive bool) {
	r.settle(p, result, sensitive)
	r.session.pages = slices.DeleteFunc(r.session.pages, func(x *pageInstance) bool { return x == p })
	p.state.close()
	for _, x := range slices.Clone(r.stack) {
		if x.page == p && x != by && !x.detached {
			r.cancel(x)
		}
	}
	events := lifecycle(p, fbs.LifecycleEventDispose)
	for i := range events {
		h := *events[i].handler
		h.concurrency, h.detached = fbs.ConcurrencyParallel, true
		events[i].handler = &h
	}
	r.now(events)
}

// settle ends the wait of the run that opened a page, nil for the runtime's
// own page.
func (r *graphRunner) settle(p *pageInstance, result pxl.Value, sensitive bool) {
	for _, x := range r.stack {
		if x.wait != nil && !x.wait.over && x.wait.page == p {
			x.wait = &pageWait{over: true, value: result, sensitive: sensitive}
		}
	}
}

// back leaves the page on top. The run that opened it goes on without a
// result.
func (r *graphRunner) back(ctx context.Context) bool {
	if r.asked() != nil {
		r.answer(ctx, answer{cancelled: true})
		return true
	}
	s := r.session
	if s.handedOff == nil && len(s.pages) < 2 { //nolint:mnd // The page and the one below it.
		return false
	}
	r.begin()
	r.leaveTop(nil, nil, false)
	r.drive(ctx)
	return len(s.pages) > 0
}

// home closes every page, for the control that leads to the home menu.
func (r *graphRunner) home(ctx context.Context) {
	r.begin()
	if len(r.stack) > 0 && r.asked() != nil {
		r.cancel(r.stack[len(r.stack)-1])
	}
	r.closeAll(nil)
	r.drive(ctx)
}

func (r *graphRunner) closeAll(by *run) {
	r.session.handedOff = nil
	r.settle(nil, nil, false)
	for _, p := range slices.Backward(slices.Clone(r.session.pages)) {
		r.closePage(p, by, nil, false)
	}
}

// leaveTop closes what is on top and brings back the page below it.
func (r *graphRunner) leaveTop(by *run, result pxl.Value, sensitive bool) {
	s := r.session
	if s.handedOff != nil {
		s.handedOff = nil
		r.settle(nil, nil, false)
	} else {
		r.closePage(s.top(), by, result, sensitive)
	}
	if top := s.top(); top != nil {
		r.later(lifecycle(top, fbs.LifecycleEventResume))
	}
}

// refusal says why the runtime's own page takes a page's place.
type refusal struct{ target *pageModel }

// admitted decides where a navigation leads: the page asked for, the one its
// guards redirect to, or a refusal (NAV-009). Redirects that come back to a
// page are refused.
func (r *graphRunner) admitted(ctx context.Context, d destination) (destination, *refusal, error) {
	var visited []*pageModel
	for {
		p := d.page
		if p == nil {
			return d, &refusal{}, nil
		}
		if p.excluded || r.session.pageOff(p) {
			return d, &refusal{target: p}, nil
		}
		if slices.Contains(visited, p) {
			return d, r.refuse(visited[0], fail(plxerr.NavigationRefused, "its guards redirect in a cycle")), nil
		}
		visited = append(visited, p)
		typed, err := r.session.checkParams("route "+p.route, p.params, d.params)
		if err != nil {
			return d, nil, err
		}
		if p.assurance > 0 {
			return d, r.refuse(p, fail(plxerr.AssuranceInsufficient, "it requires assurance AL%d, and a text channel has none", p.assurance)), nil
		}
		next, why := r.guard(ctx, d, typed)
		switch {
		case why != nil:
			return d, r.refuse(p, why), nil
		case next == nil:
			return d, nil, nil
		}
		d.page, d.params, d.sensitive = next.page, next.params, next.sensitive
	}
}

func (r *graphRunner) refuse(p *pageModel, why *runFailure) *refusal {
	why.message = "route " + p.route + ": " + why.message
	r.session.report(why.report(map[string]string{"route": p.route, "plugin": p.plugin.key}))
	return &refusal{target: p}
}

// guard runs the guards of a page in their order over its parameters and its
// initial state. It gives the destination of a redirect, nil when the page
// may open. A guard that fails or decides nothing refuses it.
func (r *graphRunner) guard(ctx context.Context, d destination, typed pxl.Map) (*destination, *runFailure) {
	p := d.page
	if len(p.guards) == 0 {
		return nil, nil
	}
	plugin, err := r.session.pluginState(p.plugin, nil)
	if err != nil {
		return nil, failureOf(err)
	}
	secret := map[string]bool{}
	for _, x := range p.params {
		if x.sensitive || d.sensitive[x.name] {
			secret[x.name] = true
		}
	}
	state, err := openScope(scopePage, scopeDecl{state: p.state}, plugin.view().withSensitive("params", typed, secret), nil)
	if err != nil {
		return nil, failureOf(err)
	}
	defer state.close()
	for _, g := range p.guards {
		end := r.alone(ctx, modeGuard, pending{handler: &handlerModel{graph: g}, env: state.view(), trigger: triggerGuard})
		if end.kind != endStopped {
			return nil, fail(plxerr.NavigationRefused, "its guard %s failed", g.id)
		}
		next, why := r.verdict(end)
		if next != nil || why != nil {
			return next, why
		}
	}
	return nil, nil
}

// verdict reads a GuardResult: nothing when it allows the page.
func (r *graphRunner) verdict(end pathEnd) (*destination, *runFailure) {
	v, _ := end.value.(pxl.Map)
	switch enumMember("GuardDecision", v["decision"]) {
	case "allow":
		return nil, nil
	case "redirect":
	case "fallback":
		return nil, fail(plxerr.NavigationRefused, "a guard refused it")
	default:
		return nil, fail(plxerr.NavigationRefused, "its guard returned no decision")
	}
	route, _ := v["route"].(string)
	if route == "" {
		return nil, fail(plxerr.NavigationRefused, "its guard redirects without a route")
	}
	next := &destination{sensitive: map[string]bool{}}
	page, ok := r.session.rel.route(route)
	if !ok {
		return next, nil
	}
	next.page = page
	texts := map[string]string{}
	given, _ := v["params"].(pxl.Map)
	for name, x := range given {
		if x != nil {
			texts[name] = textOf(x)
			next.sensitive[name] = end.sensitive
		}
	}
	params, err := paramsOfText(page.params, texts)
	if err != nil {
		return nil, fail(plxerr.NavigationRefused, "its guard redirects to %s with parameters that do not convert", route)
	}
	next.params = params
	return next, nil
}

// enumMember is the member of a registry enum: a literal carries its
// permanent ID, an expression its name.
func enumMember(enum string, v pxl.Value) string {
	if name, ok := v.(string); ok {
		return name
	}
	id, ok := v.(int64)
	if !ok {
		return ""
	}
	e, _ := registry.LookupEnum(enum)
	for _, x := range e.Values {
		if int64(x.ID) == id {
			return x.Name
		}
	}
	return ""
}

// textOf is a value as text, as a device writes it into a link.
func textOf(v pxl.Value) string {
	switch x := v.(type) {
	case string:
		return x
	case pxl.List, pxl.Map:
		return fmt.Sprint(jsonOf(x))
	default:
		return fmt.Sprint(pxl.ToJSON(nil, x))
	}
}

// destinationOf reads the route and the parameters of a step. A route that
// no page of the channel has, such as a native one, has no page.
func (r *graphRunner) destinationOf(c *actionCall) (destination, error) {
	route, ok := c.input["route"].(string)
	if !ok {
		return destination{}, fail(plxerr.ActionValueInvalid, "%s: route is not a route name", c.action.Name)
	}
	d := destination{params: pxl.Map{}, sensitive: map[string]bool{}}
	switch given := c.input["params"].(type) {
	case nil:
	case pxl.Map:
		d.params = given
	default:
		return destination{}, fail(plxerr.ActionValueInvalid, "%s: params are not an object", c.action.Name)
	}
	if page, ok := r.session.rel.route(route); ok {
		d.page = page
	}
	if !c.sensitive["params"] {
		return d, nil
	}
	named := map[string]*valueModel{}
	if v := c.raw("params"); v != nil {
		for _, e := range v.entries {
			named[e.name] = e.value
		}
	}
	for name := range d.params {
		v, known := named[name]
		d.sensitive[name] = !known || c.env.readsSensitive(v)
	}
	return d, nil
}

// visit goes to a destination for a step. As on a device the step succeeds
// whatever becomes of the page: one whose parameters do not fit is reported
// and the runtime's own page takes its place.
func (r *graphRunner) visit(ctx context.Context, d destination) *pageInstance {
	in, err := r.goTo(ctx, d)
	if err == nil {
		return in
	}
	r.session.report(err)
	covered := r.shown(nil)
	r.session.handoff(d.page)
	r.closeFor(d, nil)
	if covered != nil && r.present(covered) {
		r.later(lifecycle(covered, fbs.LifecycleEventLeave))
	}
	return nil
}

func runNavigate(ctx context.Context, c *actionCall) (actionResult, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	r := at.runner
	d, err := r.destinationOf(c)
	if err != nil {
		return actionResult{}, err
	}
	d.by = at.run
	d.mode = navigationMode(enumMember("NavigationMode", c.input["mode"]))
	if d.mode != navigatePopUntil {
		r.visit(ctx, d)
		return actionResult{}, nil
	}
	until, ok := c.input["until"].(string)
	if !ok {
		until, _ = c.input["route"].(string)
	}
	r.popUntil(at.run, until)
	return actionResult{}, nil
}

// popUntil closes pages until the one with the route is on top, or only the
// first one is left.
func (r *graphRunner) popUntil(by *run, route string) {
	s := r.session
	left := s.handedOff != nil
	if left {
		s.handedOff = nil
		r.settle(nil, nil, false)
	}
	for len(s.pages) > 1 && s.top().model.route != route {
		r.closePage(s.top(), by, nil, false)
		left = true
	}
	if top := s.top(); left && top != nil {
		r.later(lifecycle(top, fbs.LifecycleEventResume))
	}
}

// runPop closes the page on top with a result, and ends the graph. A result
// that does not have the page's type is reported and left out, so that the
// opener never gets another one (NAV-005).
func runPop(ctx context.Context, c *actionCall) (actionResult, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	r, s := at.runner, c.session
	if s.handedOff == nil && len(s.pages) < 2 { //nolint:mnd // The page and the one below it.
		return actionResult{}, fail(plxerr.NavigationRefused, "there is no route to pop")
	}
	result := c.input["result"]
	if s.handedOff == nil && result != nil {
		if result, err = s.top().model.returns(result); err != nil {
			s.report(err)
		}
	}
	r.leaveTop(at.run, result, c.sensitive["result"])
	return actionResult{stop: true}, nil
}

// returns gives a page's result with its declared type.
func (p *pageModel) returns(v pxl.Value) (pxl.Value, error) {
	if p.result == "" {
		return nil, fail(plxerr.ActionValueInvalid, "page %s declares no result type", p.key).report(nil)
	}
	t, err := p.plugin.types.ParseType(p.result)
	if err != nil {
		return nil, plxerr.Wrap(plxerr.ActionValueInvalid, err, "the result type of page %s", p.key)
	}
	typed, ok := conform(t, v)
	if !ok {
		return nil, fail(plxerr.ActionValueInvalid, "the result of page %s is not a %s", p.key, p.result).report(nil)
	}
	return typed, nil
}

// runPresent opens a dialog or a sheet: on the channel a page like any
// other, for which the run waits.
func runPresent(ctx context.Context, c *actionCall) (actionResult, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	r := at.runner
	if !r.present(at.run.page) {
		return actionResult{}, &runFailure{kind: fbs.ErrorKindCancelled, code: plxerr.NavigationRefused, message: "the page that started the run is gone"}
	}
	d, err := r.destinationOf(c)
	if err != nil {
		return actionResult{}, err
	}
	d.by, d.presents = at.run, true
	at.opened = &pageWait{page: r.visit(ctx, d)}
	return actionResult{}, nil
}

// runSwitchTab opens the first page of a tab. A text channel shows no shell
// and keeps one stack, so the pages of the other tab are closed.
func runSwitchTab(ctx context.Context, c *actionCall) (actionResult, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	tab, ok := c.input["tab"].(string)
	if !ok {
		return actionResult{}, fail(plxerr.ActionValueInvalid, "switchTab: tab is not a string")
	}
	route, ok := c.session.rel.app.tabs[tab]
	if !ok {
		return actionResult{}, fail(plxerr.NavigationRefused, "no shell has the tab %s", tab)
	}
	d := destination{params: pxl.Map{}, mode: navigateClearAndPush, by: at.run}
	if page, ok := c.session.rel.route(route); ok {
		d.page = page
	}
	at.runner.visit(ctx, d)
	return actionResult{}, nil
}

func runSetLocale(_ context.Context, c *actionCall) (actionResult, error) {
	tag, ok := c.input["locale"].(string)
	if !ok || strings.TrimSpace(tag) == "" {
		return actionResult{}, fail(plxerr.ActionValueInvalid, "setLocale: locale is not a language tag")
	}
	c.session.setLocale(tag)
	return actionResult{}, nil
}

// runLogout ends the person's session with the institution: the host is told
// first, while it still knows who it is, then nobody is signed in and every
// page is closed. A device keeps the page, so the steps after this one run
// here too.
func runLogout(ctx context.Context, c *actionCall) (actionResult, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	if h := c.session.handlers[hostLogoutAction]; h.run != nil {
		if res, err := h.run(ctx, c); err != nil {
			return res, err
		}
	}
	c.session.setIdentity(Identity{})
	at.run.detached = true
	at.runner.closeAll(at.run)
	return actionResult{}, nil
}
