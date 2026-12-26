// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package testchan is the second text channel, for tests only (CHN-028). It
// has nothing in common with USSD but the interface: every line says what it
// is, choices keep their numbers across parts, and its limits are lines and
// characters of its own. A session engine or an executor that works on both
// channels knows neither.
package testchan

import (
	"errors"
	"slices"
	"strconv"
	"strings"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// The channel's own words.
const (
	// Encoding is the channel's only encoding.
	Encoding = "plain"
	// Next asks for the next part.
	Next = "next"
	// Back, Home and Skip are the replies of the same names.
	Back = "back"
	Home = "home"
	Skip = "skip"

	// lines and chars are the size of a part when the budget names none.
	lines = 6
	chars = 240
	// smallest is the least room a part needs: one character of a line and
	// the line that leads to the next part.
	smallest = 1 + 1 + len(Next)
)

// ErrBudget says that a budget has no room for a part.
var ErrBudget = errors.New("testchan: the budget has no room for a part")

// Channel implements textchan.Channel.
type Channel struct{}

// Key is the channel's key.
func (Channel) Key() string { return "test" }

// Render returns a part of the screen, a line for each thing on it.
func (Channel) Render(s screen.Screen, part int, b textchan.Budget) (textchan.Text, error) {
	parts, err := split(content(s), b)
	if err != nil {
		return textchan.Text{}, err
	}
	part = min(max(part, 0), len(parts)-1)
	t := textchan.Text{Encoding: Encoding, Part: part, More: part < len(parts)-1}
	shown := parts[part]
	if t.More {
		shown = append(slices.Clone(shown), Next)
	}
	t.Body = strings.Join(shown, "\n")
	t.End = s.End && !t.More
	return t, nil
}

// Parse reads a reply.
func (Channel) Parse(s screen.Screen, part int, b textchan.Budget, sent string) textchan.Input {
	if sent == Next {
		parts, err := split(content(s), b)
		if err != nil || part >= len(parts)-1 {
			return textchan.Input{Part: part, Invalid: true}
		}
		return textchan.Input{Part: part + 1}
	}
	if r, ok := reply(s, sent); ok {
		return textchan.Input{Reply: &r}
	}
	return textchan.Input{Part: part, Invalid: true}
}

// reply is what the person's words mean on the screen.
func reply(s screen.Screen, sent string) (screen.Reply, bool) {
	p := s.Prompt
	switch {
	case sent == Back && s.CanBack:
		return screen.Reply{Kind: screen.ReplyBack}, true
	case sent == Home && s.CanHome:
		return screen.Reply{Kind: screen.ReplyHome}, true
	case p == nil:
		return screen.Reply{Kind: screen.ReplyContinue}, true
	case sent == Skip && p.Optional:
		return screen.Reply{Kind: screen.ReplySkip}, true
	case p.Kind == screen.PromptChoice:
		n, err := strconv.Atoi(sent)
		return screen.Reply{Kind: screen.ReplyChoice, Index: n - 1}, err == nil && n >= 1 && n <= len(p.Choices)
	case p.Kind == screen.PromptSecret:
		return screen.Reply{Kind: screen.ReplySecret, Text: sent}, sent != ""
	}
	return screen.Reply{Kind: screen.ReplyText, Text: sent}, sent != ""
}

// content is everything on a screen, a line each.
func content(s screen.Screen) []string {
	var out []string
	add := func(mark, text string) {
		if text != "" {
			out = append(out, mark+text)
		}
	}
	add("T:", s.Title)
	add("E:", s.Error)
	for _, b := range s.Body {
		add("B:", b.Text)
	}
	if p := s.Prompt; p != nil {
		add("P:", p.Label)
		add("H:", p.Hint)
		for i, c := range p.Choices {
			add(strconv.Itoa(i+1)+"=", c.Label)
		}
		if p.Optional {
			out = append(out, Skip)
		}
	}
	if s.CanBack {
		out = append(out, Back)
	}
	if s.CanHome {
		out = append(out, Home)
	}
	return out
}

// split cuts the content into parts that fit the budget with the line that
// leads on. There is always one part.
func split(content []string, b textchan.Budget) ([][]string, error) {
	room := chars
	if n, ok := b.Chars[Encoding]; ok {
		room = n
	}
	if room < smallest {
		return nil, ErrBudget
	}
	room -= 1 + len(Next)
	parts := [][]string{nil}
	used := 0
	for _, line := range content {
		for line != "" {
			last := len(parts) - 1
			left := room - used
			if len(parts[last]) > 0 {
				left--
			}
			if len(parts[last]) == lines-1 || left < min(room, utf8.RuneCountInString(line)) {
				parts, used = append(parts, nil), 0
				continue
			}
			head := line
			if utf8.RuneCountInString(line) > left {
				head = string([]rune(line)[:left])
			}
			line = line[len(head):]
			used = room - left + utf8.RuneCountInString(head)
			parts[last] = append(parts[last], head)
		}
	}
	return parts, nil
}
