// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"crypto/subtle"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// menu is where a session stands in the menu of a short code that several
// apps share (USSD-014). No app is open yet, so the engine knows nothing of
// it and the entry of the index holds it. It has no app's data.
type menu struct {
	Title map[string]string  `json:"title,omitempty"`
	Items []routing.MenuItem `json:"items"`
	// Part is the shown part of a menu that is longer than a screen.
	Part int `json:"part,omitempty"`
	// Refused says that the last answer chose nothing.
	Refused bool `json:"refused,omitempty"`
}

// repeatWindow is how long the same answer counts as delivered twice when the
// gateway does not number its events, as in the engine.
const repeatWindow = 10 * time.Second

// answered is the last answer to a menu, to tell a repeated delivery.
type answered struct {
	Sequence uint64    `json:"sequence,omitempty"`
	Text     []byte    `json:"text"`
	At       time.Time `json:"at"`
}

// screen is the menu as the channel renders it. The menu belongs to no app
// that could know the person's language, so it is in the default one.
func (m *menu) screen() screen.Screen {
	title, tag := localised(m.Title, "")
	if tag == "" {
		tag = defaultLanguage
	}
	s := screen.Screen{Title: title, Prompt: &screen.Prompt{Kind: screen.PromptChoice}, Locale: tag}
	if m.Refused {
		s.Error = notice(noticeChoose, tag)
	}
	for _, item := range m.Items {
		label, _ := localised(item.Label, tag)
		if label == "" {
			label = item.Name
		}
		s.Prompt.Choices = append(s.Prompt.Choices, screen.Choice{Label: label})
	}
	return s
}

// answer moves in the menu and returns the app that was chosen, if one was.
func (m *menu) answer(c textchan.Channel, budget textchan.Budget, sent string) *routing.AppRef {
	in := c.Parse(m.screen(), m.Part, budget, sent)
	m.Part, m.Refused = in.Part, in.Invalid
	if in.Reply == nil {
		return nil
	}
	if in.Reply.Kind != screen.ReplyChoice {
		m.Refused = true
		return nil
	}
	return &m.Items[in.Reply.Index].App
}

// entered returns what a dial opens. In a shared menu the rest of the dial
// answers it, up to a digit it does not have, and what is left after the
// choice goes on into the app (USSD-013).
func (v *visit) entered(target routing.Target) (*menu, routing.Target) {
	if target.Kind != routing.KindMenu {
		return nil, target
	}
	m := &menu{Title: target.MenuTitle, Items: target.Menu}
	// The menu belongs to no app, also when the dial is a repeated one and
	// its app is known.
	budget := budgetOf(v.handler.o.Limits, v.connection.Limits)
	for rest := target.Rest; rest != "" && !m.Refused; {
		var typed string
		typed, rest, _ = strings.Cut(rest, "*")
		if app := m.answer(v.handler.channel, budget, typed); app != nil {
			return nil, routing.Target{Kind: routing.KindApp, App: *app, Rest: rest}
		}
	}
	return m, routing.Target{}
}

// choose takes the answer to a menu, and opens the app that it chose.
func (v *visit) choose(ctx context.Context, known *entry) (textchan.Text, string) {
	if v.repeated(known.Answered) {
		return v.show(ctx, known.Menu)
	}
	h, e := v.handler, v.event
	known.Answered = &answered{Sequence: e.Sequence, Text: h.index.mac("answer", e.Text), At: h.o.Now()}
	app := known.Menu.answer(h.channel, v.budget, e.Text)
	if app != nil {
		known.App, known.Menu, v.fresh = *app, nil, true
		v.within(known)
	}
	if err := h.index.save(ctx, v.name, known, lifetimeOf(v.limits)); err != nil {
		return v.fail(ctx, "", err)
	}
	if app == nil {
		return v.show(ctx, known.Menu)
	}
	return v.open(ctx, known, routing.Target{Kind: routing.KindApp, App: known.App})
}

// show renders the menu.
func (v *visit) show(ctx context.Context, m *menu) (textchan.Text, string) {
	text, err := v.handler.channel.Render(m.screen(), m.Part, v.budget)
	if err != nil {
		return v.fail(ctx, "", err)
	}
	return text, outcomeMenu
}

// repeated says that the event is the one that was answered last, or an older
// one.
func (v *visit) repeated(last *answered) bool {
	if last == nil {
		return false
	}
	if v.event.Sequence != 0 {
		return v.event.Sequence <= last.Sequence
	}
	return subtle.ConstantTimeCompare(last.Text, v.handler.index.mac("answer", v.event.Text)) == 1 &&
		v.handler.o.Now().Sub(last.At) < repeatWindow
}
