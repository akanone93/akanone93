// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"cmp"
	"context"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// The view turns the page on top into a screen and a reply into an event
// (CHN-003, USSD-015). A page asks for one thing at a time: its inputs and
// questions in reading order, each with the text before it, then its options.

// viewPart is the name of the view's piece of the snapshot.
const viewPart = "view"

// viewState is where the person is on the pages. It never holds what was
// typed.
type viewState struct {
	// Pages are the places on the pages of the stack, in its order.
	Pages []*viewPage `json:"pages,omitempty"`
	// Shown is a hash of what the last screen offered. A reply only counts
	// when the page still offers the same.
	Shown string `json:"shown,omitempty"`
	// Error says why the last reply was refused.
	Error string `json:"error,omitempty"`

	// reported are the problems of this session that were reported, for a
	// page is walked again for every reply.
	reported map[string]bool
	// instances are the components that were shown, by their scope.
	instances map[*scopeState]*instance
}

// viewPage is the place on one page. It starts again with a new page and is
// kept while another page is on top.
type viewPage struct {
	Page string `json:"page"`
	// Done are the inputs that were answered, by the hash of their id.
	Done []string `json:"done,omitempty"`
	// Local are the values that widgets keep themselves, such as the step
	// of a wizard.
	Local map[string]localValue `json:"local,omitempty"`
	// PIN is the option that waits for the PIN.
	PIN string `json:"pin,omitempty"`
	// Secret is the page on which the institution's own gateway takes it.
	Secret *secretState `json:"secret,omitempty"`

	of *pageInstance
}

// localValue is a value a widget keeps, and what its prop said then.
type localValue struct {
	From  string `json:"from,omitempty"`
	Value string `json:"value,omitempty"`
}

func (p *viewPage) held(id, prop string) string {
	if l, ok := p.Local[id]; ok && l.From == prop {
		return l.Value
	}
	return prop
}

func (p *viewPage) hold(id, prop, value string) {
	if p.Local == nil {
		p.Local = map[string]localValue{}
	}
	p.Local[id] = localValue{From: prop, Value: value}
}

func (p *viewPage) finish(id string) {
	if id = short(id); !slices.Contains(p.Done, id) {
		p.Done = append(p.Done, id)
	}
}

func (p *viewPage) reopen(id string) {
	p.Done = slices.DeleteFunc(p.Done, func(d string) bool { return d == short(id) })
}

func (p *viewPage) finished(id string) bool { return slices.Contains(p.Done, short(id)) }

// viewOf is the view's state, read from the snapshot when the session was
// restored. The places follow the stack: a page that is new there begins at
// its start.
func (s *Session) viewOf() (*viewState, error) {
	if s.view == nil {
		v, err := readView(s.parts[viewPart])
		if err != nil {
			return nil, err
		}
		s.view = v
	}
	pages := make([]*viewPage, len(s.pages))
	for i, p := range s.pages {
		pages[i] = &viewPage{Page: p.model.id, of: p}
		if i >= len(s.view.Pages) {
			continue
		}
		was := s.view.Pages[i]
		if was.of == p || (was.of == nil && was.Page == p.model.id) {
			pages[i], was.of = was, p
		}
	}
	s.view.Pages = pages
	return s.view, nil
}

func readView(raw json.RawMessage) (*viewState, error) {
	v := &viewState{reported: map[string]bool{}, instances: map[*scopeState]*instance{}}
	if raw == nil {
		return v, nil
	}
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.DisallowUnknownFields()
	if err := dec.Decode(v); err != nil || slices.Contains(v.Pages, nil) {
		return nil, errSnapshot("the place on the page is not readable")
	}
	if _, err := dec.Token(); !errors.Is(err, io.EOF) {
		return nil, errSnapshot("something follows the place on the page")
	}
	return v, nil
}

// placeOn is the place on a page of the stack.
func (s *Session) placeOn(p *pageInstance) *viewPage {
	if v, err := s.viewOf(); err == nil {
		for _, at := range v.Pages {
			if at.of == p {
				return at
			}
		}
	}
	return &viewPage{of: p}
}

// keepView puts the view's state into the snapshot.
func (s *Session) keepView() error {
	v, err := s.viewOf()
	if err != nil {
		return err
	}
	var b bytes.Buffer
	enc := json.NewEncoder(&b)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(v); err != nil {
		return fmt.Errorf("encode the place on the page: %w", err)
	}
	s.parts[viewPart] = bytes.TrimSuffix(b.Bytes(), []byte("\n"))
	return nil
}

// reportOnce reports a problem the first time the session meets it.
func (s *Session) reportOnce(id string, err error) {
	if s.view != nil {
		if s.view.reported[id] {
			return
		}
		s.view.reported[id] = true
	}
	s.report(err)
}

// asked is the question of a run that waits, or nil.
func (s *Session) asked() *question {
	if s.runner == nil {
		return nil
	}
	return s.runner.asked()
}

// view is a screen with what the replies to it do.
type viewed struct {
	screen screen.Screen
	// seen is the hash of what the screen offers.
	seen string
	// question is set when a run asks, pin when an option waits for the PIN,
	// and asking when the page asks for an input or a choice.
	question *question
	pin      *element
	asking   *element
	// options are what can be chosen on a page that asks nothing more.
	options []*option
	// all are the elements of the page; before is the input to go back to,
	// and back goes to the step before of a page with steps.
	all    []*element
	before *element
	back   func(context.Context)
	at     *viewPage
}

// screen is what the session shows now (USSD-015).
func (s *Session) screen() (screen.Screen, error) {
	v, err := s.viewOf()
	if err != nil {
		return screen.Screen{}, err
	}
	now := s.look()
	v.Shown = now.seen
	plainSpaces(&now.screen)
	return now.screen, s.keepView()
}

// plainSpaces writes the spaces that keep an amount on one line as plain
// ones. They are not in the GSM alphabet: a single one would halve what fits
// on a screen.
func plainSpaces(s *screen.Screen) {
	plain := strings.NewReplacer("\u00a0", " ", "\u202f", " ")
	s.Title, s.Error = plain.Replace(s.Title), plain.Replace(s.Error)
	for i := range s.Body {
		s.Body[i].Text = plain.Replace(s.Body[i].Text)
	}
	if q := s.Prompt; q != nil {
		q.Label, q.Hint = plain.Replace(q.Label), plain.Replace(q.Hint)
		for i := range q.Choices {
			q.Choices[i].Label = plain.Replace(q.Choices[i].Label)
		}
	}
}

// look builds the screen without changing anything.
func (s *Session) look() *viewed {
	now := &viewed{screen: screen.Screen{Locale: s.locale.tag, CanHome: true, Labels: s.controlLabels()}}
	if s.view != nil {
		now.screen.Error = s.view.Error
	}
	for _, n := range s.notices {
		now.screen.Body = append(now.screen.Body, blocks(screen.BlockText, n.Text)...)
	}
	if q := s.asked(); q != nil {
		s.lookAtQuestion(now, q)
		return now
	}
	if s.handedOff != nil {
		s.lookAtHandoff(now)
		return now
	}
	page := s.top()
	if page == nil {
		now.screen.Body = append(now.screen.Body, blocks(screen.BlockText, s.text(textInApp))...)
		now.seen = seenHash("none")
		return now
	}
	w := s.walk(page)
	now.all, now.back, now.at = w.out, w.back, w.at
	now.screen.Title = s.titleOf(page, w.out)
	now.screen.CanBack = len(s.pages) > 1 || now.back != nil
	if now.at.PIN != "" {
		if i := slices.IndexFunc(w.out, func(e *element) bool { return e.option != nil && e.option.pin != nil && short(e.id) == now.at.PIN }); i >= 0 {
			s.lookAtPIN(now, w.out[i])
			return now
		}
	}
	s.lookAtPage(now)
	return now
}

// lookAtHandoff shows the runtime's own page, which takes the place of one
// that the person can only see in the app (CHN-008).
func (s *Session) lookAtHandoff(now *viewed) {
	now.screen.CanBack = len(s.pages) > 0
	why := textInApp
	if s.handedOff.killed {
		why = textSwitchedOff
	}
	now.screen.Body = append(now.screen.Body, blocks(screen.BlockText, s.text(why))...)
	parts := []string{"handoff"}
	if p := s.handedOff.target; p != nil {
		now.screen.Title = s.closedTitle(p)
		parts = append(parts, p.id)
	}
	if s.offersAppLink() {
		link := &option{key: sendAppLinkAction, label: s.text(textSendLink), do: s.sendAppLink}
		now.options = []*option{link}
		now.screen.Prompt = &screen.Prompt{Kind: screen.PromptChoice, Choices: choicesOf(now.options)}
		parts = append(parts, link.key)
	}
	now.seen = seenHash(parts...)
}

// closedTitle is the title of a page that is not open: only one that reads
// nothing can be shown.
func (s *Session) closedTitle(p *pageModel) string {
	if p.title == nil || p.title.kind == valueBinding || len(p.title.entries) > 0 {
		return ""
	}
	env := s.app.view()
	env.owner = &p.plugin.ownerModel
	return s.evalText(p.title, env)
}

// controlLabels are the app's own labels of the channel's controls.
func (s *Session) controlLabels() map[string]string {
	c := s.rel.app.channel
	if c == nil {
		return nil
	}
	out := map[string]string{}
	for name, v := range map[string]*valueModel{"more": c.more, "back": c.back, "home": c.home} {
		if text := s.evalText(v, s.app.view()); text != "" {
			out[name] = text
		}
	}
	if len(out) == 0 {
		return nil
	}
	return out
}

func (s *Session) evalText(v *valueModel, e evalEnv) string {
	out, err := eval(v, e)
	if err != nil {
		s.reportOnce(err.Error(), err)
	}
	text, _ := out.(string)
	return strings.TrimSpace(text)
}

func (s *Session) titleOf(p *pageInstance, all []*element) string {
	if title := s.evalText(p.model.title, p.state.view()); title != "" {
		return title
	}
	for _, e := range all {
		if e.title != "" {
			return e.title
		}
	}
	return ""
}

// seenHash is a SHA-256 over what a screen offers: the kind of its prompt
// and which options it has, never their labels or a value.
func seenHash(parts ...string) string {
	sum := sha256.Sum256([]byte(strings.Join(parts, "\n")))
	return base64.RawURLEncoding.EncodeToString(sum[:])
}

func (s *Session) lookAtQuestion(now *viewed, q *question) {
	now.question = q
	if q.Secret != nil {
		s.lookAtSecret(now, q.Secret)
		return
	}
	out := &now.screen
	out.Title, out.CanBack = q.Title, true
	out.Error = cmp.Or(out.Error, q.Error)
	out.Body = append(out.Body, blocks(screen.BlockText, q.Lines...)...)
	out.Body = append(out.Body, blocks(screen.BlockNotice, q.Notice)...)
	now.seen = seenHash(append([]string{"question", string(q.Kind), q.Title}, q.Choices...)...)
	if q.Kind != questionChoice {
		out.Prompt = &screen.Prompt{Kind: screen.PromptSecret, Label: cmp.Or(q.Label, s.text(textPIN)), Input: registry.InputPIN}
		return
	}
	out.Prompt = &screen.Prompt{Kind: screen.PromptChoice, Label: q.Label}
	for _, label := range q.Choices {
		out.Prompt.Choices = append(out.Prompt.Choices, screen.Choice{Label: label})
	}
}

func (s *Session) lookAtPIN(now *viewed, e *element) {
	now.pin = e
	if now.at.Secret != nil {
		s.lookAtSecret(now, now.at.Secret)
		return
	}
	out := &now.screen
	out.CanBack = true
	out.Body = append(out.Body, blocks(screen.BlockText, e.option.pin.reason)...)
	out.Body = append(out.Body, blocks(screen.BlockNotice, s.text(textPINVisible))...)
	out.Prompt = &screen.Prompt{Kind: screen.PromptSecret, Label: s.text(textPIN), Input: registry.InputPIN}
	now.seen = seenHash("pin", e.id, e.rows)
}

// lookAtPage shows the first input that is open with the text before it, or
// what is left when there is none.
func (s *Session) lookAtPage(now *viewed) {
	now.asking, now.before = now.next()
	out := &now.screen
	out.CanBack = out.CanBack || now.before != nil
	for _, e := range now.around() {
		for _, b := range e.text {
			// Several things that only the app has need one line.
			if b.Text != s.text(textInApp) || !slices.Contains(out.Body, b) {
				out.Body = append(out.Body, b)
			}
		}
	}
	if now.asking != nil {
		s.ask(now)
		return
	}
	parts := []string{"options", now.at.Page}
	for _, e := range now.all {
		if o := e.option; o != nil {
			now.options = append(now.options, o)
			parts = append(parts, e.id+"#"+o.key+"#"+e.rows)
		}
	}
	now.seen = seenHash(parts...)
	switch {
	case len(now.options) > 0:
		out.Prompt = &screen.Prompt{Kind: screen.PromptChoice, Choices: choicesOf(now.options)}
	case len(out.Body) > 0:
	case slices.ContainsFunc(now.all, (*element).asks):
		out.Body = blocks(screen.BlockText, s.text(textDone))
	default:
		// A page is never empty (CHN-008).
		out.Body = blocks(screen.BlockText, s.text(textInApp))
	}
}

// next is the input or question to ask, and the one before it to go back
// to. Secrets come last, whatever their place (ADR-0124), and are never gone
// back to: their value is not there any more.
func (now *viewed) next() (asking, before *element) {
	var secret []*element
	for _, e := range now.all {
		switch {
		case !e.asks():
		case e.input != nil && e.input.secret:
			secret = append(secret, e)
		case !now.at.finished(e.id) || e.problem() != "":
			return e, before
		default:
			before = e
		}
	}
	for _, e := range secret {
		if !now.at.finished(e.id) || e.problem() != "" {
			return e, before
		}
	}
	return nil, before
}

// around are the elements whose text belongs to the screen. Each text is
// shown once: before the input it leads to, or at the end. The end is also
// shown with the last secret, for the reply to that one leaves the page.
func (now *viewed) around() []*element {
	start, end, last, secrets := 0, 0, 0, 0
	for i, e := range now.all {
		if !e.asks() {
			continue
		}
		if e == now.asking {
			start, end = last, i
		}
		last = i + 1
		if e.input != nil && e.input.secret && e != now.asking && !now.at.finished(e.id) {
			secrets++
		}
	}
	rest := now.all[last:]
	if now.asking == nil {
		return rest
	}
	shown := now.all[start:end]
	if in := now.asking.input; in == nil || !in.secret || secrets > 0 {
		return shown
	}
	return slices.Concat(shown, rest)
}

func choicesOf(options []*option) []screen.Choice {
	out := make([]screen.Choice, len(options))
	for i, o := range options {
		out[i] = screen.Choice{Label: o.label, Selected: o.selected}
	}
	return out
}

// ask makes the prompt of an input or a question of the page.
func (s *Session) ask(now *viewed) {
	e, out := now.asking, &now.screen
	out.Error = cmp.Or(out.Error, e.problem())
	if e.input != nil && e.input.secret && s.sealing() != nil {
		// The secret of a form would pass this server in the clear.
		out.Body = append(out.Body, blocks(screen.BlockText, s.text(textInApp))...)
		now.seen, now.asking = seenHash("secret input", now.at.Page, e.id), nil
		return
	}
	if e.input != nil {
		out.Prompt = e.input.prompt()
		if out.Prompt.Kind == screen.PromptSecret {
			out.Body = append(out.Body, blocks(screen.BlockNotice, s.text(textPINVisible))...)
		}
		now.seen = seenHash("input", e.input.kind, now.at.Page, e.id, e.rows)
		return
	}
	c := e.choice
	parts := []string{"choice", now.at.Page, e.id, e.rows}
	for _, o := range c.options {
		parts = append(parts, o.key)
	}
	out.Prompt = &screen.Prompt{Kind: screen.PromptChoice, Label: c.label, Optional: c.optional, Choices: choicesOf(c.options)}
	if c.multiple {
		out.Prompt.Choices = append(out.Prompt.Choices, screen.Choice{Label: s.text(textFinish)})
	}
	now.seen = seenHash(parts...)
}

// problem is why an answer that was given is refused by the rules of its
// field.
func (e *element) problem() string {
	switch {
	case e.choice != nil:
		return e.choice.target.problem()
	case e.input != nil:
		return e.input.target.problem()
	default:
		return ""
	}
}

// reply applies a person's answer to the last screen. A reply that cannot
// be used leaves everything as it is and shows the screen again with the
// reason (USSD-017); the error is only for a session that cannot go on. The
// home menu is not a page, so ReplyHome is for the caller.
func (s *Session) reply(ctx context.Context, r screen.Reply) error {
	v, err := s.viewOf()
	if err != nil {
		return err
	}
	now := s.look()
	switch {
	case r.Kind == screen.ReplyHome:
	case r.Kind == screen.ReplyBack:
		s.accept()
		s.goBack(ctx, now)
	case v.Shown != now.seen:
		// What the person chose from is not what is there now.
		v.Error = s.text(textChanged)
	case now.question != nil:
		s.answer(ctx, now, r)
	case now.pin != nil && now.at.Secret != nil:
		s.giveSealed(ctx, now, r)
	case now.pin != nil:
		s.givePIN(ctx, now, r)
	case now.asking != nil && now.asking.input != nil:
		s.fillIn(ctx, now, r)
	case now.asking != nil:
		s.choose(ctx, now, r)
	case r.Kind == screen.ReplyContinue && len(now.options) == 0:
		s.accept()
	case r.Kind == screen.ReplyChoice && r.Index >= 0 && r.Index < len(now.options):
		s.accept()
		now.options[r.Index].pick(ctx, now)
		s.openPIN(ctx, now)
	default:
		v.Error = s.text(textChoose)
	}
	return s.keepView()
}

// accept ends what the last screen said: the reply to it counts.
func (s *Session) accept() { s.notices, s.view.Error = nil, "" }

func (s *Session) goBack(ctx context.Context, now *viewed) {
	switch {
	case now.question != nil:
		s.runner.answer(ctx, answer{cancelled: true})
	case now.pin != nil:
		now.at.PIN, now.at.Secret = "", nil
	case now.before != nil:
		now.at.reopen(now.before.id)
	case now.back != nil:
		now.back(ctx)
	case s.runner != nil:
		s.runner.back(ctx)
	}
}

func (s *Session) answer(ctx context.Context, now *viewed, r screen.Reply) {
	q, a := now.question, answer{choice: r.Index}
	switch {
	case q.Secret != nil:
		if a.sealed = s.answerSecret(ctx, q.Secret, r); a.sealed == nil {
			return
		}
	case q.Kind == questionChoice:
		if r.Kind != screen.ReplyChoice || r.Index < 0 || r.Index >= len(q.Choices) {
			s.view.Error = s.text(textChoose)
			return
		}
	case (r.Kind != screen.ReplySecret && r.Kind != screen.ReplyText) || strings.TrimSpace(r.Text) == "":
		s.view.Error = s.text(textRequired)
		return
	default:
		a.secret = strings.TrimSpace(r.Text)
	}
	s.accept()
	s.runner.answer(ctx, a)
}

// pick chooses an option of the page. One that submits a form again needs
// the form's secret again, which was forgotten after the first time.
func (o *option) pick(ctx context.Context, now *viewed) {
	again := false
	for _, e := range now.all {
		if e.input != nil && e.input.secret && o.submits(e.input.target) {
			now.at.reopen(e.id)
			again = true
		}
	}
	if !again {
		o.take(ctx, now)
	}
}

// take chooses an option; one that needs the PIN asks for it first.
func (o *option) take(ctx context.Context, now *viewed) {
	if o.pin == nil {
		o.do(ctx)
		return
	}
	for _, e := range now.all {
		if e.option == o {
			now.at.PIN = short(e.id)
		}
	}
}

// givePIN has the institution check the PIN before the option runs. The PIN
// is used in this call and kept nowhere.
func (s *Session) givePIN(ctx context.Context, now *viewed, r screen.Reply) {
	pin := strings.TrimSpace(r.Text)
	if (r.Kind != screen.ReplySecret && r.Kind != screen.ReplyText) || pin == "" {
		s.view.Error = s.text(textRequired)
		return
	}
	id, err := s.host.VerifyPIN(ctx, pin)
	if err != nil || !id.Authenticated {
		if err != nil {
			s.report(err)
		}
		s.view.Error = s.pinRefused(err)
		return
	}
	s.accept()
	now.at.PIN = ""
	s.setIdentity(id)
	now.pin.option.do(ctx)
}

// choose answers a question of the page.
func (s *Session) choose(ctx context.Context, now *viewed, r screen.Reply) {
	c := now.asking.choice
	switch {
	case r.Kind == screen.ReplySkip && c.optional:
		s.accept()
		now.at.finish(now.asking.id)
	case r.Kind == screen.ReplyChoice && c.multiple && r.Index == len(c.options):
		s.accept()
		c.target.touch()
		now.at.finish(now.asking.id)
	case r.Kind == screen.ReplyChoice && r.Index >= 0 && r.Index < len(c.options):
		s.accept()
		c.options[r.Index].do(ctx)
		if !c.multiple {
			c.target.touch()
			now.at.finish(now.asking.id)
		}
	default:
		s.view.Error = s.text(textChoose)
	}
}

// fillIn takes a typed value.
func (s *Session) fillIn(ctx context.Context, now *viewed, r screen.Reply) {
	in := now.asking.input
	if r.Kind == screen.ReplySkip && in.optional {
		s.accept()
		if !in.secret {
			in.clear(ctx)
			now.at.finish(now.asking.id)
			return
		}
		s.finishSecret(ctx, now)
		return
	}
	if r.Kind != screen.ReplyText && r.Kind != screen.ReplySecret {
		s.view.Error = s.text(textRequired)
		return
	}
	value, refused := in.read(r.Text)
	if refused != "" {
		s.view.Error = refused
		return
	}
	s.accept()
	if !in.secret {
		in.send(ctx, value)
		now.at.finish(now.asking.id)
		return
	}
	s.fillInSecret(ctx, now, value)
}

// fillInSecret writes a secret for this call only. After the last one the
// form is submitted at once, for the next call no longer has the value
// (ADR-0124).
func (s *Session) fillInSecret(ctx context.Context, now *viewed, value pxl.Value) {
	in, page := now.asking.input, s.top()
	defer in.target.forget(s)
	if !in.send(ctx, value) {
		if s.top() == page && s.asked() == nil {
			s.view.Error = cmp.Or(in.target.problem(), s.text(textFailed))
		}
		return
	}
	s.finishSecret(ctx, now)
}

func (s *Session) finishSecret(ctx context.Context, now *viewed) {
	in, page := now.asking.input, s.top()
	if slices.ContainsFunc(now.all, func(e *element) bool {
		return e != now.asking && e.input != nil && e.input.secret && !now.at.finished(e.id)
	}) {
		// Another secret follows, and this one is gone by then.
		s.reportOnce(now.asking.id, plxerr.New(plxerr.ChannelElementRefused,
			"node %s: a page can use one secret at a time on the channel", in.x.node.id))
		now.at.finish(now.asking.id)
		return
	}
	acted := in.acts()
	if !acted {
		// The page may offer something else now that it has the value.
		if o := submitOption(s.elements(page), in.target); o != nil {
			acted = true
			o.take(ctx, now)
		}
	}
	if s.top() != page || s.asked() != nil {
		return
	}
	status := ""
	if in.target != nil && in.target.form != nil {
		state, _ := in.target.scope.values[in.target.form.name].(pxl.Map)
		status, _ = state[formStatus].(string)
	}
	switch {
	case !acted || status == "succeeded":
		now.at.finish(now.asking.id)
	case in.target.problem() != "":
		s.view.Error = in.target.problem()
	case status == "failed" && len(s.notices) == 0:
		s.view.Error = s.text(textFailed)
	}
}

// acts reports whether the input's own handlers do more than keep the
// value. Nothing else is started after them then.
func (in *input) acts() bool {
	for _, event := range append(changeEvents(), "onSubmitted", "onFieldSubmitted", "onEditingComplete") {
		for _, h := range in.x.on(event) {
			for _, st := range h.graph.steps {
				if name := actionName(st.action); name != "setState" && name != "patchState" && name != "stop" {
					return true
				}
			}
		}
	}
	return false
}

func actionName(id uint32) string {
	for _, name := range []string{"setState", "patchState", "stop", "submitForm"} {
		if a, ok := registry.LookupAction(name); ok && a.ID == id {
			return name
		}
	}
	return ""
}

// submitOption is the option that submits the form of a secret: the first
// whose graph does, else the only one there is.
func submitOption(all []*element, t *target) *option {
	var options []*option
	for _, e := range all {
		if e.option == nil {
			continue
		}
		if e.option.submits(t) {
			return e.option
		}
		options = append(options, e.option)
	}
	if len(options) == 1 {
		return options[0]
	}
	return nil
}

// submits reports whether choosing the option submits the form of a field.
func (o *option) submits(t *target) bool {
	if t == nil || t.form == nil {
		return false
	}
	submit, _ := registry.LookupAction("submitForm")
	form, _ := submit.Input("form")
	return slices.ContainsFunc(o.handlers, func(h *handlerModel) bool {
		return slices.ContainsFunc(h.graph.steps, func(st *stepModel) bool {
			return st.action == submit.ID && propOf(st.input, form.ID).value() == t.form.name
		})
	})
}
