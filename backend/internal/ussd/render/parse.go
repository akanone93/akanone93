// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package render

import (
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Parse reads what the person sent while the part-th text of s was shown. A
// control counts only where it is shown, so that elsewhere the same
// characters can be a value.
func (c *Channel) Parse(s screen.Screen, part int, b textchan.Budget, sent string) textchan.Input {
	parts, err := c.paginate(s, b)
	if err != nil {
		return textchan.Input{Part: part, Invalid: true}
	}
	part = max(0, min(part, len(parts)-1))
	last := part == len(parts)-1
	typed := strings.TrimSpace(sent)
	if in, ok := c.control(s, part, last, asciiDigits(typed)); ok {
		return in
	}
	reply := func(r screen.Reply) textchan.Input { return textchan.Input{Reply: &r, Part: part} }
	invalid := textchan.Input{Part: part, Invalid: true}
	p := s.Prompt
	switch {
	case p == nil || s.End:
		// The rest of a closing text has not been read yet.
		if (typed == "" || !s.End) && (last || !s.End) {
			return reply(screen.Reply{Kind: screen.ReplyContinue})
		}
	case typed == "":
	case p.Kind == screen.PromptChoice:
		if n, ok := number(asciiDigits(typed)); ok && n >= 1 && n <= len(p.Choices) {
			return reply(screen.Reply{Kind: screen.ReplyChoice, Index: n - 1})
		}
	// A value is taken only where its prompt and notices were shown
	// (USSD-039).
	case takesInput(p) && last:
		kind := screen.ReplyText
		if p.Kind == screen.PromptSecret {
			kind = screen.ReplySecret
		}
		return reply(screen.Reply{Kind: kind, Text: typed})
	}
	return invalid
}

// control reads a reply that is one of the controls shown.
func (c *Channel) control(s screen.Screen, part int, last bool, typed string) (textchan.Input, bool) {
	is := func(name string) bool { return typed == c.controls[name].Key }
	reply := func(kind screen.ReplyKind) (textchan.Input, bool) {
		return textchan.Input{Reply: &screen.Reply{Kind: kind}, Part: part}, true
	}
	switch {
	case !last && is(controlMore):
		return textchan.Input{Part: part + 1}, true
	case s.End:
	case s.CanHome && is(controlHome):
		return reply(screen.ReplyHome)
	case part > 0 && is(controlBack):
		return textchan.Input{Part: part - 1}, true
	case s.CanBack && is(controlBack):
		return reply(screen.ReplyBack)
	case s.Prompt != nil && s.Prompt.Optional && (last || !takesInput(s.Prompt)) && is(controlSkip):
		return reply(screen.ReplySkip)
	}
	return textchan.Input{}, false
}

// number reads a choice number of plain digits.
func number(s string) (int, bool) {
	if strings.TrimLeft(s, "0123456789") != "" {
		return 0, false
	}
	n, err := strconv.Atoi(s)
	return n, err == nil
}

// asciiDigits reads the Arabic-Indic, extended Arabic-Indic and full-width
// digits a handset's keyboard may send.
func asciiDigits(s string) string {
	return strings.Map(func(r rune) rune {
		for _, zero := range []rune{'\u0660', '\u06f0', '\uff10'} {
			if r >= zero && r <= zero+9 {
				return '0' + r - zero
			}
		}
		return r
	}, s)
}
