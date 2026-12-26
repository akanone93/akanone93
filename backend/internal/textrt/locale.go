// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/l10n"
	"github.com/nightCode42/plux3/backend/internal/l10n/mf"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
)

// fallbackLocale formats the numbers of a message when the bundle has no
// data for the language, as the device runtime does.
const fallbackLocale = "en"

// catalogue is a bundle's messages in one language with the data to format
// them. It is read when a session first needs it, since an app may ship
// twenty languages and a server sees two of them; the sessions of a release
// share it.
type catalogue struct {
	section []byte
	once    sync.Once
	// messages are found by the ID of their key. formats is nil when the
	// bundle has no usable data for the language.
	messages map[string]*mf.Message
	formats  *l10n.Locale
}

func (c *catalogue) read() {
	c.once.Do(func() {
		t := fbs.GetRootAsLocale(c.section, 0)
		if data := t.DataBytes(); len(data) > 0 {
			if l, err := l10n.Parse(data); err == nil {
				c.formats = l
			}
		}
		c.messages = make(map[string]*mf.Message, t.MessagesLength())
		for _, m := range items(t.MessagesLength(), t.Messages) {
			c.messages[idOf(m.Key(nil))] = parseMessage(m)
		}
	})
}

// parseMessage reads a message's tree, or its text when the bundle is older
// than the tree or the tree is damaged; a text that is no message is shown
// as it is written.
func parseMessage(m *fbs.Message) *mf.Message {
	if m.AstLength() > 0 {
		if parsed, err := mf.Decode(m.AstBytes()); err == nil {
			return parsed
		}
	}
	text := string(m.Text())
	if parsed, err := mf.Parse(text); err == nil {
		return parsed
	}
	return &mf.Message{Nodes: []mf.Node{{Kind: mf.KindText, Text: text}}}
}

// readCatalogues finds the languages of a bundle.
func (d *decoder) readCatalogues() map[string]*catalogue {
	out := map[string]*catalogue{}
	for _, s := range d.b.Sections {
		if s.Kind != bundle.SectionL10n {
			continue
		}
		tag := strings.TrimRight(string(s.ID[:]), "\x00")
		out[tag] = &catalogue{section: slices.Clone(s.Data)}
		// The section itself and, once read, its messages as trees.
		d.size += 4 * int64(len(s.Data))
	}
	return out
}

// localeModel is a language of a session.
type localeModel struct {
	tag string
	// chain are the languages a message is looked up in, the app's default
	// last (I18N-006).
	chain []string
}

// supported are the languages the app declares and those its bundle has
// messages for.
func (a *appModel) supported() []string {
	out := append([]string{a.defaultLocale}, a.locales...)
	for tag := range a.catalogues {
		out = append(out, tag)
	}
	slices.Sort(out)
	return slices.Compact(out)
}

// negotiate picks the language for a wish along the parents of CLDR, the
// app's default for no wish or one it cannot meet.
func (r *Release) negotiate(wish string) localeModel {
	fallback := r.app.defaultLocale
	tag := fallback
	if wish != "" {
		if found, err := l10n.Resolve(wish, r.supported, fallback); err == nil {
			tag = found
		}
	}
	chain, err := l10n.Chain(tag)
	if err != nil {
		chain = []string{tag}
	}
	if !slices.Contains(chain, fallback) {
		chain = append(chain, fallback)
	}
	return localeModel{tag: tag, chain: chain}
}

// Languages are the locales a session can have, sorted, the app's default
// among them.
func (r *Release) Languages() []string { return slices.Clone(r.supported) }

// formats is the CLDR data of a language, or nil when the app has none.
func (a *appModel) formats(tag string) *l10n.Locale {
	c, ok := a.catalogues[tag]
	if !ok {
		return nil
	}
	c.read()
	return c.formats
}

// message finds a message of a bundle.
func (o *ownerModel) message(tag, key string) *mf.Message {
	c, ok := o.catalogues[tag]
	if !ok {
		return nil
	}
	c.read()
	return c.messages[key]
}

// translate gives the message of a key in the session's language, or in the
// next one of the fallback chain that has it. The messages of the bundle
// that asks come before the app's. It is false when no language has the key.
func (s *Session) translate(owner *ownerModel, key string, args map[string]pxl.Value) (string, bool) {
	key = strings.ToLower(key)
	for i, tag := range s.locale.chain {
		m := owner.message(tag, key)
		if m == nil {
			m = s.rel.app.message(tag, key)
		}
		if m == nil {
			continue
		}
		if i > 0 && tag != s.locale.chain[0] {
			s.fellBack(key, tag)
		}
		return s.format(m, key, args), true
	}
	return "", false
}

// fellBack reports once per session that a message is missing in the
// session's language.
func (s *Session) fellBack(key, tag string) {
	id := s.locale.tag + " " + key
	if s.missing[id] {
		return
	}
	s.missing[id] = true
	s.noted = append(s.noted, Event{Name: eventL10nMissing, Attributes: map[string]string{"key": key, "requested": s.locale.tag, "resolved": tag}})
	s.report(plxerr.New(plxerr.TranslationFallback, "message %s is missing in %s; %s is shown", key, s.locale.tag, tag))
}

func (s *Session) format(m *mf.Message, key string, args map[string]pxl.Value) string {
	loc := s.rel.app.formats(s.locale.tag)
	if loc == nil {
		var err error
		if loc, err = l10n.Load(fallbackLocale); err != nil {
			s.report(plxerr.New(plxerr.MessageFormatFailed, "there is no data to format messages with"))
			return ""
		}
	}
	in := make(map[string]any, len(args))
	for name, v := range args {
		if a := messageArg(v); a != nil {
			in[name] = a
		}
	}
	text, err := m.Format(loc, in)
	if err != nil {
		s.report(plxerr.New(plxerr.MessageFormatFailed, "message %s has an argument it cannot show", key))
	}
	return text
}

// messageArg converts a value for the message formatter; nil when a message
// cannot show it.
func messageArg(v pxl.Value) any {
	const (
		secondsPerDay    = 24 * 60 * 60
		secondsPerMinute = 60
	)
	switch x := v.(type) {
	case string, bool, int64, float64:
		return x
	case decimal.Decimal:
		if d, err := l10n.ParseDecimal(x.String()); err == nil {
			return d
		}
		return nil
	case pxl.Date:
		return civil(time.Unix(int64(x)*secondsPerDay, 0))
	case pxl.DateTime:
		return civil(time.UnixMilli(x.Millis).Add(time.Duration(x.Offset) * secondsPerMinute * time.Second))
	default:
		return nil
	}
}

// civil is the date and time of day that t shows in UTC.
func civil(t time.Time) l10n.CalendarDate {
	t = t.UTC()
	return l10n.GregorianDate(t.Year(), int(t.Month()), t.Day(), t.Hour(), t.Minute(), t.Second())
}

// localeContext is what the format and l10n functions of PXL see for the
// documents of a bundle, or nil when the app has no data for the language:
// those functions then fail, as on a device.
func (s *Session) localeContext(owner *ownerModel) *pxl.LocaleContext {
	if c, ok := s.contexts[owner]; ok {
		return c
	}
	var c *pxl.LocaleContext
	if loc := s.rel.app.formats(s.locale.tag); loc != nil {
		c = &pxl.LocaleContext{Locale: loc, Translate: func(key string, args map[string]string) (string, bool) {
			in := make(map[string]pxl.Value, len(args))
			for k, v := range args {
				in[k] = v
			}
			return s.translate(owner, key, in)
		}}
	}
	s.contexts[owner] = c
	return c
}

// setLocale changes the session's language (USSD-018) and lets everything
// that reads it follow.
func (s *Session) setLocale(wish string) {
	s.locale = s.rel.negotiate(wish)
	s.contexts = map[*ownerModel]*pxl.LocaleContext{}
	if s.app != nil {
		s.app.refresh()
	}
}
