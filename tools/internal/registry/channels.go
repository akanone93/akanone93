// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package registry

import (
	"encoding/json"
	"slices"
	"strings"
)

// ChannelsDir holds the text channels, one file per channel (CHN-002).
const ChannelsDir = "schema/channels"

// Channel is a text channel an app can be used through (ADR-0123).
type Channel struct {
	Channel     string            `json:"channel"`
	ID          uint32            `json:"id"`
	Phase       string            `json:"phase"`
	Title       string            `json:"title"`
	Description string            `json:"description"`
	Encodings   []ChannelEncoding `json:"encodings"`
	Controls    []ChannelControl  `json:"controls"`
	File        string            `json:"-"`
	Schema      json.RawMessage   `json:"$schema,omitempty"`
}

// ChannelEncoding is a character encoding of a channel's screens; Limit is
// the key of the limit that holds its budget (LIM-001).
type ChannelEncoding struct {
	Name        string `json:"name"`
	Limit       string `json:"limit"`
	Description string `json:"description"`
}

// ChannelControl is a reply every screen of a channel understands.
type ChannelControl struct {
	Name        string            `json:"name"`
	Key         string            `json:"key"`
	Label       map[string]string `json:"label"`
	Description string            `json:"description"`
}

// ChannelClass says how a text channel treats a widget or an action.
type ChannelClass struct {
	Class   string `json:"class"`
	Mapping string `json:"mapping,omitempty"`
	Input   string `json:"input,omitempty"`
	Reason  string `json:"reason,omitempty"`
}

// The classes of CHN-002.
const (
	ClassNative  = "native"
	ClassSilent  = "silent"
	ClassMapped  = "mapped"
	ClassBlocked = "blocked"
)

var (
	channelMappings = []string{
		"choice", "input", "line-next-screen", "menu", "option", "paged-text", "pin-step", "sca", "screen",
		"sms-content", "sms-link", "text", "title",
	}
	channelInputs = []string{"amount", "date", "iban", "number", "otp", "phone", "pin", "secret", "text"}
)

// ChannelMappings returns what an element can become on a text channel.
func ChannelMappings() []string { return slices.Clone(channelMappings) }

// ChannelInputs returns the kinds of typed input of a text channel.
func ChannelInputs() []string { return slices.Clone(channelInputs) }

// checkChannels checks the channel definitions.
func checkChannels(p *problems, channels []*Channel) {
	uniqueIDs(p, channels, func(c *Channel) (string, string, uint32) { return c.File, c.Channel, c.ID })
	for _, c := range channels {
		checkSentence(p, c.File, "description", c.Description)
		seen := map[string]string{}
		for _, ctl := range c.Controls {
			checkSentence(p, c.File, "control "+ctl.Name+" description", ctl.Description)
			if other, dup := seen[ctl.Key]; dup {
				p.add(c.File, "controls %s and %s share the key %s", other, ctl.Name, ctl.Key)
			}
			seen[ctl.Key] = ctl.Name
		}
		for _, e := range c.Encodings {
			checkSentence(p, c.File, "encoding "+e.Name+" description", e.Description)
		}
	}
}

// checkClasses checks an element's classes: one for every registered
// channel, and each with exactly the fields its class needs (CHN-002).
func checkClasses(p *problems, file string, channels []*Channel, classes map[string]ChannelClass) {
	for _, c := range channels {
		if _, ok := classes[c.Channel]; !ok {
			p.add(file, "no class for the channel %s (CHN-002)", c.Channel)
		}
	}
	for _, name := range sortedKeys(classes) {
		if !slices.ContainsFunc(channels, func(c *Channel) bool { return c.Channel == name }) {
			p.add(file, "unknown channel %q", name)
			continue
		}
		checkClass(p, file+": channel "+name, classes[name])
	}
}

func checkClass(p *problems, loc string, c ChannelClass) {
	if c.Mapping != "" && !slices.Contains(channelMappings, c.Mapping) {
		p.add(loc, "unknown mapping %q", c.Mapping)
	}
	if (c.Mapping == "input") != (c.Input != "") {
		p.add(loc, "input names the kind of the mapping input, and only of it")
	}
	if c.Input != "" && !slices.Contains(channelInputs, c.Input) {
		p.add(loc, "unknown input %q", c.Input)
	}
	switch c.Class {
	case ClassNative:
	case ClassMapped:
		if c.Mapping == "" {
			p.add(loc, "a mapped element names its mapping")
		}
	case ClassSilent, ClassBlocked:
		if c.Mapping != "" {
			p.add(loc, "a %s element has no mapping", c.Class)
		}
	default:
		p.add(loc, "unknown class %q", c.Class)
	}
	if (c.Class == ClassBlocked) != (strings.TrimSpace(c.Reason) != "") {
		p.add(loc, "a blocked element, and only one, has a reason")
	}
	if c.Reason != "" {
		checkSentence(p, loc, "reason", c.Reason)
	}
}
