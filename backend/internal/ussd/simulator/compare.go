// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package simulator

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
	"github.com/nightCode42/plux3/backend/internal/ussd/render"
)

// Change says what a version does to a page or a channel.
type Change string

// The changes.
const (
	ChangeNone    Change = "same"
	ChangeAdded   Change = "added"
	ChangeRemoved Change = "removed"
	ChangeChanged Change = "changed"
)

// ChannelDiff is what a release changes on one text channel (CHN-029).
type ChannelDiff struct {
	Channel string `json:"channel"`
	// Pages are those a person reaches from the home menu in either version,
	// in the order they are reached.
	Pages []PageDiff `json:"pages"`
	// Truncated says that there are more screens than were followed.
	Truncated bool `json:"truncated,omitempty"`
	// Problem is the code of why the screens could not be made; there are no
	// pages then.
	Problem string `json:"problem,omitempty"`
}

// PageDiff is one page in both versions. The home menu and the other screens
// that belong to no page have neither a plugin nor a page.
type PageDiff struct {
	Plugin string           `json:"plugin"`
	Page   string           `json:"page"`
	Change Change           `json:"change"`
	Before []ComparedScreen `json:"before"`
	After  []ComparedScreen `json:"after"`
}

// ComparedScreen is a text a person sees.
type ComparedScreen struct {
	Text       string `json:"text"`
	Encoding   string `json:"encoding"`
	Characters int    `json:"characters"`
	Allowed    int    `json:"allowed"`
	// Changed says that the other version has no such text on the page.
	Changed bool `json:"changed,omitempty"`
}

// Compare lists the screens that a person reaches from the home menu in two
// versions of an app, by page, with what changed. A version that is nil or
// is not on the channel has no screens; without any in either version ok is
// false. The same two versions always give the same result: the walk has its
// own clock and answers every question the same way.
func Compare(ctx context.Context, before, after *Project) (out ChannelDiff, ok bool, err error) {
	out = ChannelDiff{Channel: registry.ChannelUSSD, Pages: []PageDiff{}}
	was, wasMore, err := reach(ctx, before)
	if err != nil {
		return out, false, err
	}
	is, isMore, err := reach(ctx, after)
	if err != nil {
		return out, false, err
	}
	out.Truncated = wasMore || isMore
	for _, p := range append(slices.Clone(is), was...) {
		if !slices.ContainsFunc(out.Pages, func(d PageDiff) bool { return d.Plugin == p.plugin && d.Page == p.page }) {
			out.Pages = append(out.Pages, compare(p.plugin, p.page, find(was, p), find(is, p)))
		}
	}
	return out, len(out.Pages) > 0, nil
}

func find(in []reached, p reached) []ComparedScreen {
	for _, x := range in {
		if x.plugin == p.plugin && x.page == p.page {
			return x.screens
		}
	}
	return []ComparedScreen{}
}

func compare(plugin, page string, before, after []ComparedScreen) PageDiff {
	d := PageDiff{Plugin: plugin, Page: page, Change: ChangeNone, Before: marked(before, after), After: marked(after, before)}
	changed := func(s ComparedScreen) bool { return s.Changed }
	switch {
	case len(before) == 0:
		d.Change = ChangeAdded
	case len(after) == 0:
		d.Change = ChangeRemoved
	case slices.ContainsFunc(d.Before, changed) || slices.ContainsFunc(d.After, changed):
		d.Change = ChangeChanged
	}
	return d
}

// marked marks the screens whose text the other version does not have.
func marked(screens, other []ComparedScreen) []ComparedScreen {
	out := slices.Clone(screens)
	for i, s := range out {
		out[i].Changed = !slices.ContainsFunc(other, func(o ComparedScreen) bool { return o.Text == s.Text })
	}
	return out
}

// reached is a page with the screens it shows.
type reached struct {
	plugin, page string
	screens      []ComparedScreen
}

// step is a screen whose replies are still to be followed.
type step struct {
	snapshot []byte
	world    *world
	screen   screen.Screen
	depth    int
}

// walk follows an app from its home menu.
type walk struct {
	release *textrt.Release
	channel *render.Channel
	budget  textchan.Budget
	pages   []reached
	queue   []step
	// deepest is how many screens a session may show, and left how many more
	// screens are listed.
	deepest, left int
	truncated     bool
}

// walkTime is the clock of every walk.
func walkTime() time.Time { return time.Date(2026, time.January, 1, 9, 0, 0, 0, time.UTC) }

// reach lists the pages of a version, none when it is not on the channel.
func reach(ctx context.Context, p *Project) (pages []reached, truncated bool, err error) {
	if p == nil {
		return nil, false, nil
	}
	set := p.Limits
	if set.IsZero() {
		set = limits.Defaults()
	}
	rel, err := p.release()
	if code, ok := plxerr.CodeOf(err); ok && code == plxerr.TextReleaseUnavailable {
		return nil, false, nil // The app or every plugin is off the channel.
	}
	if err != nil {
		return nil, false, err
	}
	ch, ok := registry.LookupChannel(registry.ChannelUSSD)
	if !ok {
		return nil, false, errors.New("simulator: the registry has no USSD channel")
	}
	most := int(set.Get(limits.UssdScreensPerSession))
	w := &walk{release: rel, channel: render.New(ch), budget: budgetOf(set, p.Profile.Limits), deepest: most, left: most}
	home := newWorld(walkTime)
	home.profile.Consent = textrt.ConsentGranted
	c, err := textrt.StartConversation(ctx, rel, conversation(home), textrt.Entry{Locale: defaultLocale(p)})
	if err != nil {
		return nil, false, fmt.Errorf("simulator: open the home menu: %w", err)
	}
	// Each entry of the home menu has the room of a session.
	if q := c.Screen().Prompt; q != nil {
		w.left *= max(1, len(q.Choices))
	}
	if err := w.visit(c, home, 0); err != nil {
		return nil, false, err
	}
	for len(w.queue) > 0 && ctx.Err() == nil {
		next := w.queue[0]
		w.queue = w.queue[1:]
		if err := w.follow(ctx, next); err != nil {
			return nil, false, err
		}
	}
	if ctx.Err() != nil {
		return nil, false, fmt.Errorf("simulator: list the screens: %w", ctx.Err())
	}
	return w.pages, w.truncated, nil
}

func defaultLocale(p *Project) string {
	if p.Locale != "" || p.Result.Project == nil || p.Result.Project.App.Doc == nil {
		return p.Locale
	}
	return p.Result.Project.App.Doc.DefaultLocale
}

func conversation(w *world) textrt.ConversationOptions {
	return textrt.ConversationOptions{Host: w, Channel: registry.ChannelUSSD}
}

// visit lists the screen of a conversation and, when it is new on its page,
// queues it to be followed.
func (w *walk) visit(c *textrt.Conversation, in *world, depth int) error {
	now, place := c.Screen(), c.Place()
	i := slices.IndexFunc(w.pages, func(p reached) bool { return p.plugin == place.Plugin && p.page == place.Page })
	if i < 0 {
		i = len(w.pages)
		w.pages = append(w.pages, reached{plugin: place.Plugin, page: place.Page})
	}
	fresh := false
	for part := 0; ; part++ {
		text, err := w.channel.Render(now, part, w.budget)
		if err != nil {
			return fmt.Errorf("simulator: draw a screen: %w", err)
		}
		if !slices.ContainsFunc(w.pages[i].screens, func(s ComparedScreen) bool { return s.Text == text.Body }) {
			if w.left == 0 {
				w.truncated = true
				return nil
			}
			w.left--
			fresh = true
			encoding, n := render.Measure(text.Body)
			w.pages[i].screens = append(w.pages[i].screens, ComparedScreen{Text: text.Body, Encoding: encoding, Characters: n, Allowed: w.budget.Chars[encoding]})
		}
		if !text.More {
			break
		}
	}
	if !fresh || now.End {
		return nil
	}
	if depth >= w.deepest {
		w.truncated = true
		return nil
	}
	snapshot, err := c.Snapshot()
	if err != nil {
		return fmt.Errorf("simulator: keep a screen: %w", err)
	}
	w.queue = append(w.queue, step{snapshot: snapshot, world: in, screen: now, depth: depth})
	return nil
}

// follow gives every reply to a screen and visits what comes of it.
func (w *walk) follow(ctx context.Context, from step) error {
	if q := from.screen.Prompt; q != nil && q.Kind != screen.PromptChoice {
		return w.fill(ctx, from, *q)
	}
	for _, r := range repliesTo(from.screen) {
		c, in, _, err := w.reply(ctx, from, r)
		if err != nil {
			return err
		}
		if err := w.visit(c, in, from.depth+1); err != nil {
			return err
		}
	}
	return nil
}

// fill answers an input with the first example that it and what the app does
// with it accept. An example that only the input accepts comes next, then
// leaving the input empty. When none will do the walk ends here, and the
// result says so.
func (w *walk) fill(ctx context.Context, from step, q screen.Prompt) error {
	kind := screen.ReplyText
	if q.Kind == screen.PromptSecret {
		kind = screen.ReplySecret
	}
	replies := make([]screen.Reply, 0, len(examples(q.Input))+1)
	for _, text := range examples(q.Input) {
		replies = append(replies, screen.Reply{Kind: kind, Text: text})
	}
	if q.Optional {
		replies = append(replies, screen.Reply{Kind: screen.ReplySkip})
	}
	var (
		second   *textrt.Conversation
		secondIn *world
	)
	for _, r := range replies {
		c, in, failed, err := w.reply(ctx, from, r)
		if err != nil {
			return err
		}
		if c.Screen().Error != "" {
			continue
		}
		if !failed {
			return w.visit(c, in, from.depth+1)
		}
		if second == nil {
			second, secondIn = c, in
		}
	}
	if second != nil {
		return w.visit(second, secondIn, from.depth+1)
	}
	w.truncated = true
	return nil
}

// reply goes back to a screen and answers it, in a world of its own; failed
// says that something went wrong in the app.
func (w *walk) reply(ctx context.Context, from step, r screen.Reply) (c *textrt.Conversation, in *world, failed bool, err error) {
	in = from.world.clone()
	o := conversation(in)
	o.Log = slog.New(codes(func(code string) { failed = failed || code != plxerr.ChannelElementRefused.String() }))
	if c, err = textrt.ResumeConversation(ctx, w.release, o, from.snapshot); err != nil {
		return nil, nil, false, fmt.Errorf("simulator: go back to a screen: %w", err)
	}
	if err := c.Reply(ctx, r); err != nil {
		return nil, nil, false, fmt.Errorf("simulator: answer a screen: %w", err)
	}
	return c, in, failed, nil
}

// repliesTo are the replies worth following. Back and home lead to what was
// seen.
func repliesTo(s screen.Screen) []screen.Reply {
	if s.Prompt == nil {
		return []screen.Reply{{Kind: screen.ReplyContinue}}
	}
	out := make([]screen.Reply, len(s.Prompt.Choices))
	for i := range out {
		out[i] = screen.Reply{Kind: screen.ReplyChoice, Index: i}
	}
	return out
}

// examples are what a person could type for an input, the likeliest first.
func examples(input string) []string {
	switch input {
	case registry.InputAmount:
		return []string{"100", "10", "1", "1000"}
	case registry.InputNumber:
		return []string{"12", "100", "5", "1", "1000"}
	case registry.InputDate:
		return []string{"01/01/2026", "01/01/2000", "31/12/2030", "0900"}
	case registry.InputIBAN:
		return []string{"GB33BUKB20201555555555"}
	case registry.InputPhone:
		return []string{"+251911000000"}
	case registry.InputPIN, registry.InputOTP, registry.InputSecret:
		var out []string
		for _, n := range []int{4, 6, 5, 8, 7, 10, 12} {
			out = append(out, strings.Repeat("1", n))
		}
		return out
	}
	return []string{"Example", "example@example.com", "100", "12"}
}
