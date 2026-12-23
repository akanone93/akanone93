// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package render turns the screens of package screen into USSD texts within
// an operator's budget, and replies into what they mean (USSD-015, USSD-016,
// CHN-003). It is pure: no I/O, no clock, no state, so that any instance
// renders the same part of the same screen the same way.
package render

import (
	"errors"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// ErrBudget says that a budget cannot hold the controls of a screen and one
// character of its text.
var ErrBudget = errors.New("ussd render: the budget is too small for the screen")

// The names of the controls in the channel's registry entry.
const (
	controlBack = "back"
	controlHome = "home"
	controlMore = "more"
	controlSkip = "skip"
)

// Channel is the renderer of one text channel.
type Channel struct {
	key      string
	controls map[string]registry.Control
}

var _ textchan.Channel = (*Channel)(nil)

// New returns the renderer of a channel of the registry, which gives the
// keys and labels of the controls.
func New(ch registry.Channel) *Channel {
	c := &Channel{key: ch.Key, controls: make(map[string]registry.Control, len(ch.Controls))}
	for _, control := range ch.Controls {
		c.controls[control.Name] = control
	}
	return c
}

// Key is the channel's key in the registry.
func (c *Channel) Key() string { return c.key }

// Render returns the part-th text of s; a part beyond the last one is the
// last one, and a negative part the first.
func (c *Channel) Render(s screen.Screen, part int, b textchan.Budget) (textchan.Text, error) {
	parts, err := c.paginate(s, b)
	if err != nil {
		return textchan.Text{}, err
	}
	part = max(0, min(part, len(parts)-1))
	body := parts[part].text()
	encoding, _ := measure(body)
	last := part == len(parts)-1
	return textchan.Text{Body: body, Encoding: encoding, Part: part, More: !last, End: s.End && last}, nil
}

// line returns a control as it is shown: its key and its label, which is the
// app's own, else the channel's in the longest matching language of locale,
// else the English one.
func (c *Channel) line(name string, s screen.Screen) string {
	control := c.controls[name]
	label := oneLine(s.Labels[name])
	for tag := s.Locale; label == "" && tag != ""; tag = tag[:max(0, strings.LastIndexByte(tag, '-'))] {
		label = control.Label[tag]
	}
	if label == "" {
		label = control.Label["en"]
	}
	return control.Key + " " + label
}

// oneLine joins the lines of a text that must stay on one.
func oneLine(s string) string { return strings.ReplaceAll(lines(s), "\n", " ") }

// lines trims every line of a text and drops the empty ones: a screen has no
// blank lines.
func lines(s string) string {
	var out []string
	for _, l := range strings.Split(s, "\n") {
		if l = strings.TrimSpace(l); l != "" {
			out = append(out, l)
		}
	}
	return strings.Join(out, "\n")
}
