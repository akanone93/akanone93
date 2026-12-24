// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"context"
	"encoding/json"
	"math"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// Session is one person's use of a release: the pages they have open and
// the state behind them. One goroutine at a time uses it, and it holds
// nothing that does not fit in its snapshot but what is computed again or is
// sensitive.
type Session struct {
	rel  *Release
	host Host
	// subject places the person in rollouts and experiments (CHN-023).
	subject       string
	authenticated bool
	// user, flags and experiments are the roots of the same names. The last
	// two start as the release's defaults.
	user, flags, experiments pxl.Map

	locale   localeModel
	contexts map[*ownerModel]*pxl.LocaleContext
	missing  map[string]bool

	app     *scopeState
	plugins map[string]*scopeState
	// pages is the stack; the last one is shown.
	pages []*pageInstance

	// problems are what a device would report as telemetry; none of them
	// stops a session.
	problems []error
	// validate judges a form after each write: it sets the errors and
	// whether the form is valid.
	validate func(e evalEnv, f *formModel, state pxl.Map) pxl.Map
	// The parts of the executor (action.go); handlers are by action name.
	runner   runner
	loader   loader
	handlers map[string]actionHandler
	// notices are the lines the next screen begins with.
	notices []notice
	// handedOff is set while the runtime's own page, which says that the
	// content is available in the app, stands on top of the stack.
	handedOff *handoffState
	// view is the person's place on the pages (view.go); nil until it is
	// needed.
	view *viewState
	// parts are further pieces of the snapshot, by name: each belongs to the
	// code that puts it there, which keeps secrets out of it.
	parts map[string]json.RawMessage
	// rollouts are what assign draws from; nil for a session that was
	// restored, which keeps the values it had.
	rollouts *Rollouts
	// enrolled are the variants the person was drawn into, by experiment.
	enrolled map[string]string
	// control says what is switched off now, nil for nothing (CHN-024).
	control Control
	// emit takes the session's telemetry: the host, until the executor puts
	// the channel and the person's consent in between. noted are the events of
	// code that computes and has no context; the executor emits them.
	emit  func(context.Context, Event)
	noted []Event
	// changing says that a step has called something that may have changed
	// data outside the session (USSD-019).
	changing bool
}

// sessionOptions says how a session begins.
type sessionOptions struct {
	// locale is the language the person wishes, empty for none.
	locale, subject string
	identity        Identity
	// rollouts are the flags and experiments that run now (CHN-023), nil for
	// the defaults of the release.
	rollouts *Rollouts
}

// pageInstance is a page on the stack.
type pageInstance struct {
	model  *pageModel
	params pxl.Map
	// sensitive names the parameters that are, or were computed from,
	// sensitive values.
	sensitive  map[string]bool
	state      *scopeState
	components map[string]*componentInstance
	// saved are the components of a snapshot that were not shown yet.
	saved map[string]savedComponent
}

// componentInstance is a component on a page, found by the path of its node.
type componentInstance struct {
	model *componentModel
	state *scopeState
}

// newSession starts a session without a page.
func newSession(rel *Release, h Host, o sessionOptions) (*Session, error) {
	s := blankSession(rel, h, o.locale, o.subject)
	s.rollouts = o.rollouts
	s.readIdentity(o.identity)
	if err := s.openApp(nil); err != nil {
		return nil, err
	}
	return s, nil
}

func blankSession(rel *Release, h Host, locale, subject string) *Session {
	s := &Session{
		rel: rel, host: h, subject: subject,
		flags: rel.app.flags, experiments: rel.app.experiments,
		locale: rel.negotiate(locale), contexts: map[*ownerModel]*pxl.LocaleContext{}, missing: map[string]bool{},
		plugins: map[string]*scopeState{}, parts: map[string]json.RawMessage{},
	}
	s.validate = s.judge
	s.emit = func(ctx context.Context, e Event) { s.host.Emit(ctx, e) }
	return s
}

func (s *Session) openApp(saved *savedScope) error {
	app := s.rel.app
	st, err := openScope(scopeApp, scopeDecl{state: app.state, sources: app.sources}, evalEnv{session: s, owner: &app.ownerModel}, saved)
	s.app = st
	return err
}

// Release is the sequence of the release the session runs.
func (s *Session) Release() int64 { return s.rel.sequence }

// report keeps a problem for telemetry.
func (s *Session) report(err error) { s.problems = append(s.problems, err) }

// takeProblems returns the problems since the last call.
func (s *Session) takeProblems() []error {
	out := s.problems
	s.problems = nil
	return out
}

// setIdentity says who the person is, after a PIN was verified (USSD-020).
func (s *Session) setIdentity(id Identity) {
	s.readIdentity(id)
	s.app.refresh()
}

// readIdentity makes the `user` root: the attributes the app declares, null
// for one that is absent or does not have its type, and `authenticated`
// (HST-011). A problem names the attribute, never its value.
func (s *Session) readIdentity(id Identity) {
	user := pxl.Map{"authenticated": id.Authenticated}
	declared := map[string]bool{}
	for _, d := range s.rel.app.user {
		declared[d.name] = true
		user[d.name] = nil
		raw, ok := id.User[d.name]
		if !ok {
			continue
		}
		v, ok := typedJSON(d.typ, raw)
		if !ok {
			s.report(plxerr.New(plxerr.UserContextInvalid, "user context: %s is not a %s", d.name, d.typ))
			continue
		}
		user[d.name] = v
	}
	for name := range id.User {
		if !declared[name] {
			s.report(plxerr.New(plxerr.UserContextInvalid, "user context: an attribute is not declared"))
		}
	}
	s.user, s.authenticated = user, id.Authenticated
}

// typedJSON reads JSON as a value of a type.
func typedJSON(t *pxl.Type, raw json.RawMessage) (pxl.Value, bool) {
	if t == nil {
		return nil, false
	}
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.UseNumber()
	var v any
	if err := dec.Decode(&v); err != nil {
		return nil, false
	}
	out, err := pxl.FromJSON(t, v)
	return out, err == nil
}

// device is the `device` root. A text channel is no platform and has no
// display settings, so it claims none; no assurance is claimed either.
func (s *Session) device() pxl.Map {
	direction := "ltr"
	if f := s.rel.app.formats(s.locale.tag); f != nil && f.IsRTL() {
		direction = "rtl"
	}
	return pxl.Map{
		"platform": "", "osVersion": "", "locale": s.locale.tag, "textScale": 1.0, "darkMode": false, "sizeClass": "compact",
		"assuranceLevel": "AL0", "reduceMotion": false, "boldText": false, "highContrast": false, "screenReader": false,
		"textDirection": direction, "calendar": s.rel.app.calendar,
	}
}

// dataRoot is the `data` root: every source in sight by name.
func (e evalEnv) dataRoot() pxl.Map {
	out := pxl.Map{}
	for _, s := range []*scopeState{e.app, e.plugin, e.page} {
		if s == nil {
			continue
		}
		for name, v := range s.data {
			out[name] = v
		}
	}
	return out
}

// pluginState is the state of a plugin, which starts when the plugin is
// first used and lives as long as the session.
func (s *Session) pluginState(p *pluginModel, saved *savedScope) (*scopeState, error) {
	if st, ok := s.plugins[p.id]; ok {
		return st, nil
	}
	st, err := openScope(scopePlugin, scopeDecl{state: p.state, sources: p.sources}, evalEnv{session: s, owner: &p.ownerModel, app: s.app}, saved)
	if err != nil {
		return nil, err
	}
	s.plugins[p.id] = st
	return st, nil
}

// top is the page that is shown, or nil.
func (s *Session) top() *pageInstance {
	if len(s.pages) == 0 {
		return nil
	}
	return s.pages[len(s.pages)-1]
}

// push opens a page on top of the others. Its parameters are checked first
// (NAV-007), and nothing changes when they are refused. sensitive names
// those that were computed from sensitive values.
func (s *Session) push(p *pageModel, params pxl.Map, sensitive map[string]bool) (*pageInstance, error) {
	if p.excluded {
		return nil, plxerr.New(plxerr.ChannelElementRefused, "page %s is not part of the channel", p.key)
	}
	typed, err := s.checkParams("route "+p.route, p.params, params)
	if err != nil {
		return nil, err
	}
	return s.open(p, typed, sensitive, nil)
}

func (s *Session) open(p *pageModel, params pxl.Map, sensitive map[string]bool, saved *savedPage) (*pageInstance, error) {
	plugin, err := s.pluginState(p.plugin, nil)
	if err != nil {
		return nil, err
	}
	in := &pageInstance{model: p, params: params, sensitive: map[string]bool{}, components: map[string]*componentInstance{}}
	for _, d := range p.params {
		if d.sensitive || sensitive[d.name] {
			in.sensitive[d.name] = true
		}
	}
	var state *savedScope
	if saved != nil {
		state, in.saved = &saved.State, saved.Components
	}
	env := plugin.view()
	env = env.withSensitive("params", params, in.sensitive)
	in.state, err = openScope(scopePage, scopeDecl{state: p.state, forms: p.forms, sources: p.sources}, env, state)
	if err != nil {
		return nil, err
	}
	s.pages = append(s.pages, in)
	return in, nil
}

// pop closes the page on top. The last page stays: closing it would leave
// nothing to show.
func (s *Session) pop() bool {
	if len(s.pages) < 2 { //nolint:mnd // The page and the one below it.
		return false
	}
	s.top().state.close()
	s.pages = s.pages[:len(s.pages)-1]
	return true
}

// replace opens a page in the place of the one on top.
func (s *Session) replace(p *pageModel, params pxl.Map, sensitive map[string]bool) (*pageInstance, error) {
	below := len(s.pages) - 1
	in, err := s.push(p, params, sensitive)
	if err != nil || below < 0 {
		return in, err
	}
	s.pages[below].state.close()
	s.pages = slices.Delete(s.pages, below, below+1)
	return in, nil
}

// component is the state of a component instance at a path of the page. It
// starts when the component is first shown, from the snapshot if there was
// one, and follows its props afterwards.
func (p *pageInstance) component(path string, c *componentModel, outer evalEnv, props pxl.Map, sensitive map[string]bool) (*scopeState, error) {
	outer.owner = c.owner
	env := outer.withSensitive("props", props, sensitive)
	if in, ok := p.components[path]; ok {
		if in.model == c {
			in.state.setEnv(env)
			in.state.refresh()
			return in.state, nil
		}
		in.state.close()
		delete(p.components, path)
	}
	var state *savedScope
	if was, ok := p.saved[path]; ok && was.Component == c.id {
		state = &was.State
	}
	st, err := openScope(scopeComponent, scopeDecl{state: c.state, forms: c.forms}, env, state)
	if err != nil {
		return nil, err
	}
	delete(p.saved, path)
	p.components[path] = &componentInstance{model: c, state: st}
	return st, nil
}

// checkParams gives the values of parameters or props with their types. All
// problems are in one error, and none shows a value.
func (s *Session) checkParams(what string, decls []*paramModel, given pxl.Map) (pxl.Map, error) {
	out, known := pxl.Map{}, map[string]bool{}
	var problems []string
	for _, d := range decls {
		known[d.name] = true
		v, ok := given[d.name]
		switch {
		case ok:
			typed, fits := conform(d.typ, v)
			if !fits {
				problems = append(problems, d.name+" is not a "+d.typ.String())
			}
			out[d.name] = typed
		case d.def != nil:
			out[d.name] = s.constantOf(d)
		case d.required || (d.typ != nil && !d.typ.Nullable()):
			problems = append(problems, d.name+" is missing")
		default:
			out[d.name] = nil
		}
	}
	for name := range given {
		if !known[name] {
			problems = append(problems, name+" is not declared")
		}
	}
	if len(problems) == 0 {
		return out, nil
	}
	slices.Sort(problems)
	return nil, plxerr.New(plxerr.RouteParametersInvalid, "%s: %s", what, strings.Join(problems, "; "))
}

// constantOf gives the default of a parameter.
func (s *Session) constantOf(d *paramModel) pxl.Value {
	v, err := eval(d.def, evalEnv{owner: &s.rel.app.ownerModel})
	if err != nil {
		s.report(plxerr.Wrap(plxerr.PropValueInvalid, err, "the default of parameter %s", d.name))
	}
	return v
}

// paramsOfText reads parameters that arrive as text, from a sub-code or a
// link (NAV-008). A name the page does not declare stays a text, so that
// checkParams refuses it.
func paramsOfText(decls []*paramModel, given map[string]string) (pxl.Map, error) {
	out := pxl.Map{}
	for name, text := range given {
		out[name] = text
	}
	for _, d := range decls {
		text, ok := given[d.name]
		if !ok {
			continue
		}
		v, ok := fromText(d.typ, text)
		if !ok {
			return nil, plxerr.New(plxerr.RouteParametersInvalid, "%s is not a %s", d.name, d.typ)
		}
		out[d.name] = v
	}
	return out, nil
}

// fromText reads a value written as text. A type with parts has no such
// form.
func fromText(t *pxl.Type, text string) (pxl.Value, bool) {
	if t == nil {
		return nil, false
	}
	switch t.Kind() {
	case pxl.KindBool:
		return text == "true", text == "true" || text == "false"
	case pxl.KindInt:
		n, err := strconv.ParseInt(text, 10, 64)
		return n, err == nil
	case pxl.KindDouble:
		f, err := strconv.ParseFloat(text, 64)
		return f, err == nil && !math.IsNaN(f) && !math.IsInf(f, 0)
	case pxl.KindString, pxl.KindEnum, pxl.KindDecimal, pxl.KindDate, pxl.KindDateTime:
		v, err := pxl.FromJSON(t, text)
		return v, err == nil
	default:
		return nil, false
	}
}
