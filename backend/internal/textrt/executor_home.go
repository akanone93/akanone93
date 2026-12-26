// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"cmp"
	"context"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Consent is what a person said about the use of their data (CHN-021).
type Consent string

// The answers. Nothing but necessary telemetry leaves a session without
// ConsentGranted (SEC-161).
const (
	ConsentUnknown Consent = ""
	ConsentGranted Consent = "granted"
	ConsentRefused Consent = "refused"
)

// Profile is what a person chose at the first contact with an app.
type Profile struct {
	// Locale is the language they chose, empty for none yet.
	Locale  string
	Consent Consent
}

// ProfileStore keeps the profile of the person of the session (USSD-018,
// CHN-021).
type ProfileStore interface {
	// Load returns the zero Profile for a person who was never asked.
	Load(ctx context.Context) (Profile, error)
	Save(ctx context.Context, p Profile) error
}

// ProfileHost is a Host that also knows the person's profile. With another
// one the questions of the first contact come back in every session.
type ProfileHost interface {
	Profile() ProfileStore
}

func loadProfile(ctx context.Context, h Host) (Profile, error) {
	ph, ok := h.(ProfileHost)
	if !ok {
		return Profile{}, nil
	}
	p, err := ph.Profile().Load(ctx)
	if err != nil {
		return Profile{}, storeUnavailable(err)
	}
	return p, nil
}

// keepProfile saves the person's choices. A failure is reported: they are
// asked again in the next session.
func (c *Conversation) keepProfile(ctx context.Context) {
	c.locale = c.s.locale.tag
	h, ok := c.s.host.(ProfileHost)
	if !ok {
		return
	}
	p := Profile{Consent: c.state.Consent}
	if c.state.Asked {
		p.Locale = c.locale
	}
	if err := h.Profile().Save(ctx, p); err != nil {
		c.s.report(storeUnavailable(err))
	}
}

// offer is an option of a screen around the pages. key tells it from the
// others whatever its label says.
type offer struct {
	key, label string
	do         func(ctx context.Context) error
}

func offered(options []offer) string {
	keys := []string{"around"}
	for _, o := range options {
		keys = append(keys, o.key)
	}
	return seenHash(keys...)
}

// isAround says whether the person sees a screen around the pages. The home
// menu is one when no page is open and nothing waits for them.
func (c *Conversation) isAround() bool {
	return c.state.Place != placeInside || (c.s.top() == nil && c.s.handedOff == nil && c.s.asked() == nil)
}

// around makes that screen; false when the person is on a page.
func (c *Conversation) around() (screen.Screen, []offer, bool) {
	if !c.isAround() {
		return screen.Screen{}, nil, false
	}
	now := screen.Screen{Title: c.title(), Error: c.refused, Locale: c.s.locale.tag, Labels: c.s.controlLabels()}
	for _, n := range c.s.notices {
		now.Body = append(now.Body, blocks(screen.BlockText, n.Text)...)
	}
	var options []offer
	prompt := &screen.Prompt{Kind: screen.PromptChoice}
	switch c.state.Place {
	case placeLanguage:
		options, prompt.Label = c.languages(), c.s.text(textLanguage)
		// The first contact has nothing to go back to.
		now.CanBack = c.state.Asked
	case placeConsent:
		options = []offer{c.consents("yes", textYes, ConsentGranted), c.consents("no", textNo, ConsentRefused)}
		now.Body = append(now.Body, blocks(screen.BlockText, c.s.text(textConsent))...)
	case placeClosed:
		why := textGoodbye
		if c.o.Control != nil && c.o.Control.AppKilled() {
			why = textSwitchedOff
		}
		now.Body, now.End = append(now.Body, blocks(screen.BlockText, c.s.text(why))...), true
	default:
		options = c.home()
	}
	for _, o := range options {
		prompt.Choices = append(prompt.Choices, screen.Choice{Label: o.label, Selected: o.key == "language "+c.s.locale.tag && c.state.Asked})
	}
	if len(options) > 0 {
		now.Prompt = prompt
	}
	plainSpaces(&now)
	return now, options, true
}

// title is the app's title for the channel, else its name.
func (c *Conversation) title() string {
	var title string
	if ch := c.s.rel.app.channel; ch != nil {
		title = c.s.evalText(ch.title, c.s.app.view())
	}
	return cmp.Or(title, c.s.rel.app.name)
}

// pick applies a reply to a screen around the pages.
func (c *Conversation) pick(ctx context.Context, r screen.Reply) error {
	_, options, _ := c.around()
	switch {
	case c.state.Place == placeClosed:
	case r.Kind == screen.ReplyBack && c.state.Place == placeLanguage && c.state.Asked:
		c.state.Place = placeInside
	case r.Kind == screen.ReplyBack || r.Kind == screen.ReplyHome:
	case c.state.Shown != offered(options):
		// What the person chose from is not what is there now.
		c.refused = c.s.text(textChanged)
	case r.Kind == screen.ReplyChoice && r.Index >= 0 && r.Index < len(options):
		c.s.notices = nil
		return options[r.Index].do(ctx)
	default:
		c.refused = c.s.text(textChoose)
	}
	return nil
}

// home is the menu of the app (USSD-014): the entries it lists, else every
// plugin of the channel, in the app's order. What is switched off is not
// there. The language follows when there are several, and the way out.
func (c *Conversation) home() []offer {
	rel := c.s.rel
	var out []offer
	add := func(key, label string, page *pageModel) {
		if page == nil || label == "" || c.s.pageOff(page) {
			return
		}
		out = append(out, offer{key: key, label: label, do: func(ctx context.Context) error {
			c.open(ctx, page, pxl.Map{})
			return nil
		}})
	}
	var menu []menuEntryModel
	if rel.app.channel != nil {
		menu = rel.app.channel.menu
	}
	if len(menu) == 0 {
		for _, p := range rel.plugins {
			menu = append(menu, menuEntryModel{plugin: p.id})
		}
	}
	for _, m := range menu {
		label := c.s.evalText(m.label, c.s.app.view())
		if m.page != "" {
			page, _ := rel.page(m.page)
			add("page "+m.page, cmp.Or(label, c.pageLabel(page)), page)
			continue
		}
		if p := rel.pluginByID(m.plugin); p != nil {
			add("plugin "+m.plugin, cmp.Or(label, c.pluginLabel(p)), p.first())
		}
	}
	if len(rel.supported) > 1 {
		out = append(out, offer{key: "language", label: c.s.text(textLanguage), do: func(context.Context) error {
			c.state.Place, c.state.Asked = placeLanguage, true
			return nil
		}})
	}
	return append(out, offer{key: "leave", label: c.s.text(textLeave), do: func(ctx context.Context) error {
		c.state.Place = placeClosed
		c.emit(ctx, Event{Name: eventSessionEnd, Attributes: map[string]string{attrDuration: milliseconds(c.since())}})
		return nil
	}})
}

func (c *Conversation) pluginLabel(p *pluginModel) string {
	env := c.s.app.view()
	env.owner = &p.ownerModel
	return cmp.Or(c.s.evalText(p.label, env), p.name)
}

// pageLabel is the title of a page that is not open: only one that reads
// nothing can be shown.
func (c *Conversation) pageLabel(p *pageModel) string {
	if p == nil {
		return ""
	}
	if title := c.s.closedTitle(p); title != "" {
		return title
	}
	return c.pluginLabel(p.plugin)
}

// languages are the languages of the app, each named in itself (USSD-018).
func (c *Conversation) languages() []offer {
	var out []offer
	for _, tag := range c.s.rel.supported {
		out = append(out, offer{key: "language " + tag, label: languageName(tag, c.s.rel.supported), do: func(ctx context.Context) error {
			c.s.setLocale(tag)
			c.state.Asked = true
			c.keepProfile(ctx)
			return c.proceed(ctx)
		}})
	}
	return out
}

func (c *Conversation) consents(key string, label viewText, answer Consent) offer {
	return offer{key: "consent " + key, label: c.s.text(label), do: func(ctx context.Context) error {
		c.state.Consent = answer
		c.keepProfile(ctx)
		return c.proceed(ctx)
	}}
}

// languageName is the name of a language in the language itself, with the
// region when the app has it more than once. One that has no name here is
// shown by its tag.
func languageName(tag string, all []string) string {
	language, rest, _ := strings.Cut(tag, "-")
	name, ok := languageNames(language)
	if !ok {
		return tag
	}
	for _, other := range all {
		if l, _, _ := strings.Cut(other, "-"); other != tag && l == language && rest != "" {
			return name + " (" + rest + ")"
		}
	}
	return name
}

// languageNames gives the name of a language by its code, as the Unicode
// CLDR has it.
func languageNames(code string) (string, bool) {
	name, ok := map[string]string{
		"aa": "Qafar", "am": "አማርኛ", "ar": "العربية", "bn": "বাংলা", "de": "Deutsch", "el": "Ελληνικά", "en": "English", "es": "Español",
		"fa": "فارسی", "fr": "Français", "ha": "Hausa", "he": "עברית", "hi": "हिन्दी", "id": "Indonesia", "ig": "Igbo", "it": "Italiano",
		"ja": "日本語", "ko": "한국어", "ms": "Melayu", "nl": "Nederlands", "om": "Afaan Oromoo", "pl": "Polski", "pt": "Português", "rw": "Ikinyarwanda",
		"ru": "Русский", "sid": "Sidaamu Afo", "so": "Soomaali", "sw": "Kiswahili", "th": "ไทย", "ti": "ትግርኛ", "tr": "Türkçe", "uk": "Українська",
		"ur": "اردو", "vi": "Tiếng Việt", "yo": "Yorùbá", "zh": "中文", "zu": "isiZulu",
	}[code]
	return name, ok
}
