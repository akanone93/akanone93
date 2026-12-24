// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Entry is where a conversation begins (USSD-014).
type Entry struct {
	// Plugin is the key of a plugin, and Page the key or the route of a page
	// in it, empty for its entry page. A Page without a Plugin is a route of
	// the app. Without either the app's home menu opens.
	Plugin, Page string
	// Params are the parameters of the page as text.
	Params map[string]string
	// Rest is what was dialled after the entry, such as "2*500". It answers
	// the first screens as if it had been typed there.
	Rest string
	// Locale is the language the person has chosen, empty for none yet, and
	// Subject what places them in experiments and flags (CHN-023).
	Locale, Subject string
	Identity        Identity
}

// ConversationOptions is what a conversation needs besides its release, at
// the start and again each time it goes on.
type ConversationOptions struct {
	Host Host
	// Control is what is switched off now, nil for nothing.
	Control Control
	// Rollouts are the flags and experiments that run now, and Facts what
	// targeting rules compare besides the language and the user's attributes,
	// which the conversation adds. The person's consent decides about
	// experiments, whatever Consent says here.
	Rollouts Rollouts
	// Channel is the key of the text channel, the tag of every event; empty
	// for USSD.
	Channel string
	// Log takes the codes of problems; nil for no log.
	Log *slog.Logger
	// Tracer takes the traces of the runs with every value that is not
	// sensitive, as a development build of the app gives them (ACT-030,
	// ACT-031). It is for previews; nil for none.
	Tracer Tracer
}

// Conversation is a person's session with an app on a text channel: the
// pages of the release and the screens around them, which are the choice of
// a language, the question for consent, the home menu and the end. One
// goroutine at a time uses it.
type Conversation struct {
	s *Session
	r *graphRunner
	l *dataLoader
	o ConversationOptions

	state conversationState
	now   screen.Screen
	// refused says why the last reply to a screen around the pages did not
	// count.
	refused string
	// evicted is set when what the person was shown is switched off since:
	// their reply was for that.
	evicted bool
	// locale is the language that the profile has.
	locale string
}

// conversationPart is the name of the conversation's piece of a snapshot.
const conversationPart = "conversation"

// placeName is a screen around the pages.
type placeName string

const (
	// placeInside is a page, or the home menu when none is open.
	placeInside   placeName = ""
	placeLanguage placeName = "language"
	placeConsent  placeName = "consent"
	placeClosed   placeName = "closed"
)

// conversationState is what a conversation keeps between two replies besides
// its session. It holds nothing that was typed.
type conversationState struct {
	Version int       `json:"v"`
	Place   placeName `json:"place,omitempty"`
	// Shown is a hash of what the last screen around the pages offered.
	Shown string `json:"shown,omitempty"`
	// Entry is what opens once the questions of the first contact are
	// answered; nil afterwards.
	Entry *savedEntry `json:"entry,omitempty"`
	// Asked says that the language was chosen, now or in an earlier session.
	Asked   bool    `json:"asked,omitempty"`
	Consent Consent `json:"consent,omitempty"`
	// Began is when the session started, in milliseconds.
	Began int64 `json:"began"`
	// Seen and From are the page that was on top and its route, and Told
	// what was emitted once, all for telemetry.
	Seen string   `json:"seen,omitempty"`
	From string   `json:"from,omitempty"`
	Told []string `json:"told,omitempty"`
	// Changing says that a run that is not finished has already changed
	// something.
	Changing bool `json:"changing,omitempty"`
}

// savedEntry is an Entry that waits. The parameters that the page marks as
// sensitive are not in it, and neither is Rest, which may be a PIN.
type savedEntry struct {
	Plugin string            `json:"plugin,omitempty"`
	Page   string            `json:"page,omitempty"`
	Params map[string]string `json:"params,omitempty"`
}

// StartConversation begins a session with an app. It ends on a screen
// whatever the entry names: what this channel does not have ends on the page
// that says where to find it (CHN-008).
func StartConversation(ctx context.Context, rel *Release, o ConversationOptions, e Entry) (*Conversation, error) {
	if rel == nil || o.Host == nil {
		return nil, errors.New("textrt: a conversation needs a release and a host")
	}
	c := &Conversation{state: conversationState{
		Version: snapshotVersion, Asked: e.Locale != "", Began: o.Host.Now().UnixMilli(),
		Entry: &savedEntry{Plugin: e.Plugin, Page: e.Page, Params: e.Params},
	}}
	known, err := loadProfile(ctx, o.Host)
	if e.Locale == "" && known.Locale != "" {
		e.Locale, c.state.Asked = known.Locale, true
	}
	c.state.Consent = known.Consent
	s, failed := newSession(rel, o.Host, sessionOptions{locale: e.Locale, subject: e.Subject, identity: e.Identity})
	if failed != nil {
		return nil, failed
	}
	c.use(s, o)
	if err != nil {
		s.report(err)
	}
	c.emit(ctx, Event{Name: eventSessionStart, Attributes: map[string]string{"release_sequence": strconv.FormatInt(rel.sequence, 10)}})
	if err := c.proceed(ctx); err != nil {
		return nil, err
	}
	direct := c.state.Entry == nil
	if err := c.settle(ctx); err != nil {
		return nil, err
	}
	if direct {
		return c, c.typeAhead(ctx, e.Rest)
	}
	return c, nil
}

// ResumeConversation goes on from a snapshot, on the release it was made
// with. An app that was switched off since is PLX-4502 (CHN-024).
func ResumeConversation(ctx context.Context, rel *Release, o ConversationOptions, snapshot []byte) (*Conversation, error) {
	if rel == nil || o.Host == nil {
		return nil, errors.New("textrt: a conversation needs a release and a host")
	}
	if o.Control != nil && o.Control.AppKilled() {
		return nil, plxerr.New(plxerr.TextReleaseUnavailable, "the app is switched off")
	}
	s, err := restore(rel, o.Host, snapshot)
	if err != nil {
		return nil, err
	}
	c := &Conversation{}
	if err := decodeNumbers(s.parts[conversationPart], &c.state); err != nil || c.state.Version != snapshotVersion {
		return nil, errSnapshot("its place is not readable")
	}
	c.use(s, o)
	if err := c.l.resume(ctx); err != nil {
		return nil, err
	}
	if err := c.r.resume(); err != nil {
		return nil, err
	}
	s.changing = c.state.Changing
	c.evicted = c.r.evict(ctx)
	// The reply is read against this screen. What the last one offered stays
	// noted, so that a reply to something else does not count.
	if now, _, ok := c.around(); ok {
		c.now = now
		return c, nil
	}
	if _, err := s.viewOf(); err != nil {
		return nil, err
	}
	c.now = s.look().screen
	plainSpaces(&c.now)
	return c, nil
}

// PinnedRelease reads the sequence of the release a snapshot was made with
// (CHN-013).
func PinnedRelease(snapshot []byte) (int64, error) {
	doc, err := decodeSnapshot(snapshot)
	return doc.Release, err
}

// use puts the parts of the session together.
func (c *Conversation) use(s *Session, o ConversationOptions) {
	if o.Channel == "" {
		o.Channel = registry.ChannelUSSD
	}
	if o.Log == nil {
		o.Log = slog.New(slog.DiscardHandler)
	}
	c.o, c.s, c.locale = o, s, s.locale.tag
	s.control, s.emit = o.Control, c.emit
	s.handlers = controlHandlers()
	maps.Copy(s.handlers, hostHandlers())
	c.l = newLoader(s)
	s.loader = c.l
	c.r = newRunner(s, runnerOptions{tracer: c.traced, values: o.Tracer != nil})
	s.runner = c.r
}

// Screen is what the person sees now.
func (c *Conversation) Screen() screen.Screen { return c.now }

// Release is the sequence of the release.
func (c *Conversation) Release() int64 { return c.s.Release() }

// FinishBySMS says whether a call that takes too long goes on without the
// person, who then gets the result as a message (CHN-020).
func (c *Conversation) FinishBySMS() bool {
	ch := c.s.rel.app.channel
	return ch != nil && ch.slowCall == fbs.SlowCallPolicySms
}

// Interrupted is what to tell the person if the session ends here: something
// when a flow that is not finished has already changed data (USSD-019).
func (c *Conversation) Interrupted() string {
	if !c.s.changing {
		return ""
	}
	return c.s.text(textInterrupted, "app", c.title())
}

// Reply applies the person's answer to the last screen and makes the next
// one.
func (c *Conversation) Reply(ctx context.Context, r screen.Reply) error {
	c.refused = ""
	leaves := r.Kind == screen.ReplyHome || r.Kind == screen.ReplyBack
	switch {
	case c.evicted && !leaves:
	case c.isAround():
		if err := c.pick(ctx, r); err != nil {
			return err
		}
	case r.Kind == screen.ReplyHome:
		if _, err := c.s.viewOf(); err != nil {
			return err
		}
		c.s.accept()
		c.r.home(ctx)
	default:
		if err := c.s.reply(ctx, r); err != nil {
			return err
		}
	}
	c.evicted = false
	return c.settle(ctx)
}

// typeAhead answers the first screens with what was dialled. It stops at
// the first one the rest does not fit, and at one that asks for a secret: a
// dialled PIN stays in the call log of the phone.
func (c *Conversation) typeAhead(ctx context.Context, rest string) error {
	if rest == "" {
		return nil
	}
	typed := strings.Split(rest, "*")
	most := int(c.s.rel.limits.Get(limits.UssdScreensPerSession))
	for _, text := range typed[:min(len(typed), most)] {
		r, ok := dialled(c.now, text)
		if !ok {
			return nil
		}
		if err := c.Reply(ctx, r); err != nil {
			return err
		}
		if c.now.Error != "" {
			return nil
		}
	}
	return nil
}

// dialled is a dialled number or text as a reply to a screen.
func dialled(now screen.Screen, text string) (screen.Reply, bool) {
	p := now.Prompt
	switch {
	case p == nil || now.End || text == "":
		return screen.Reply{}, false
	case p.Kind == screen.PromptChoice:
		n, err := strconv.Atoi(text)
		return screen.Reply{Kind: screen.ReplyChoice, Index: n - 1}, err == nil && n >= 1 && n <= len(p.Choices)
	default:
		return screen.Reply{Kind: screen.ReplyText, Text: text}, p.Kind == screen.PromptInput
	}
}

// proceed asks what the first contact has to ask, then opens the entry.
func (c *Conversation) proceed(ctx context.Context) error {
	c.state.Place = placeInside
	switch {
	case c.o.Control != nil && c.o.Control.AppKilled():
		c.state.Place = placeClosed
		return nil
	case !c.state.Asked && len(c.s.rel.supported) > 1:
		c.state.Place = placeLanguage
		return nil
	case c.state.Consent == ConsentUnknown && c.s.rel.app.channel != nil && c.s.rel.app.channel.consent:
		c.state.Place = placeConsent
		return nil
	case c.state.Entry == nil:
		return nil
	}
	e := *c.state.Entry
	c.state.Entry = nil
	rollouts := c.o.Rollouts
	rollouts.Consent, rollouts.Facts = c.state.Consent == ConsentGranted, c.facts()
	c.s.rollouts = &rollouts
	if err := assign(ctx, c.s); err != nil {
		return err
	}
	c.enter(ctx, e)
	return nil
}

// facts are what targeting rules compare. A device's own facts, such as its
// operating system, are missing, so that a rule on one never matches.
func (c *Conversation) facts() map[string]any {
	out := map[string]any{}
	maps.Copy(out, c.o.Rollouts.Facts)
	out["locale"] = c.s.locale.tag
	for name, v := range c.s.user {
		switch x := v.(type) {
		case string, bool, float64:
			out["user."+name] = x
		case int64:
			out["user."+name] = float64(x)
		}
	}
	return out
}

// enter opens what was dialled or linked; nothing for the home menu.
func (c *Conversation) enter(ctx context.Context, e savedEntry) {
	if e.Plugin == "" && e.Page == "" {
		return
	}
	page := c.s.rel.entryOf(e.Plugin, e.Page)
	if page == nil {
		c.s.handoff(nil)
		return
	}
	params, err := paramsOfText(page.params, e.Params)
	if err != nil {
		c.s.report(err)
		c.s.handoff(page)
		return
	}
	c.open(ctx, page, params)
}

// open goes to a page from outside the pages. Parameters that do not fit are
// reported; the person sees where to find the page instead (CHN-008).
func (c *Conversation) open(ctx context.Context, page *pageModel, params pxl.Map) {
	if err := c.r.open(ctx, page, params, nil); err != nil {
		c.s.report(err)
		c.s.handoff(page)
	}
}

// entryOf finds the page an entry names, nil when the channel has none such.
func (r *Release) entryOf(plugin, page string) *pageModel {
	if plugin == "" {
		found, _ := r.route(page)
		return found
	}
	p, ok := r.plugin(plugin)
	if !ok {
		return nil
	}
	if page == "" {
		return p.first()
	}
	i := slices.IndexFunc(p.pages, func(x *pageModel) bool { return x.key == page || x.route == page })
	if i < 0 {
		return nil
	}
	return p.pages[i]
}

// first is the page a plugin opens with: its entry page, else the first one
// that belongs to the channel.
func (p *pluginModel) first() *pageModel {
	if p.entry != nil {
		return p.entry
	}
	for _, x := range p.pages {
		if !x.excluded {
			return x
		}
	}
	return nil
}

// settle makes the screen after a step. Data that is asked for in between
// may change it, so it is made again until nothing is.
func (c *Conversation) settle(ctx context.Context) error {
	for range c.s.rel.limits.Get(limits.ActionQueueLength) {
		c.r.evict(ctx)
		if now, options, ok := c.around(); ok {
			c.now, c.state.Shown = now, offered(options)
			break
		}
		now, err := c.s.screen()
		if err != nil {
			return err
		}
		c.now, c.state.Shown = now, ""
		if !c.l.reload(ctx) {
			break
		}
		env := c.s.app.view()
		if top := c.s.top(); top != nil {
			env = top.state.view()
		}
		c.r.fire(ctx, nil, env, nil, false)
	}
	// A step that was cut short may have changed something although its run
	// is gone.
	if ctx.Err() == nil && len(c.r.stack) == 0 {
		c.s.changing = false
	}
	if c.s.locale.tag != c.locale {
		c.state.Asked = true // An action of the app chose it.
		c.keepProfile(ctx)
	}
	c.l.savePersisted(ctx)
	c.viewedPage()
	c.tell(ctx)
	return nil
}

// Snapshot is everything needed to go on elsewhere, without secrets and
// sensitive values.
func (c *Conversation) Snapshot() ([]byte, error) {
	if err := c.l.save(); err != nil {
		return nil, err
	}
	if err := c.r.save(); err != nil {
		return nil, err
	}
	state := c.state
	state.Changing = c.s.changing
	if e := state.Entry; e != nil {
		state.Entry = c.s.rel.keepable(*e)
	}
	data, err := json.Marshal(state)
	if err != nil {
		return nil, fmt.Errorf("textrt: encode the place of a conversation: %w", err)
	}
	c.s.parts[conversationPart] = data
	return c.s.Snapshot()
}

// keepable is an entry without the parameters that must not be stored: those
// the page marks as sensitive, and those it does not know.
func (r *Release) keepable(e savedEntry) *savedEntry {
	kept := map[string]string{}
	if page := r.entryOf(e.Plugin, e.Page); page != nil {
		for _, d := range page.params {
			if text, ok := e.Params[d.name]; ok && !d.sensitive {
				kept[d.name] = text
			}
		}
	}
	e.Params = kept
	return &e
}

// since is how long the session has lasted.
func (c *Conversation) since() time.Duration {
	return c.s.host.Now().Sub(time.UnixMilli(c.state.Began))
}
