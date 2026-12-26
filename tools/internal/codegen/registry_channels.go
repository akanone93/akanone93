// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package codegen

import (
	"bytes"
	"fmt"
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/tools/internal/registry"
)

// writeGoChannel renders one Channel literal.
func writeGoChannel(b *bytes.Buffer, c *registry.Channel) {
	fmt.Fprintf(b, "{\nKey: %q, ID: %d, Phase: %q, Title: %q, Description: %q,\nEncodings: []Encoding{\n", c.Channel, c.ID, c.Phase, c.Title, c.Description)
	for _, e := range c.Encodings {
		fmt.Fprintf(b, "{Name: %q, Limit: %q, Description: %q},\n", e.Name, e.Limit, e.Description)
	}
	b.WriteString("},\nControls: []Control{\n")
	for _, ctl := range c.Controls {
		fmt.Fprintf(b, "{Name: %q, Key: %q, Label: map[string]string{", ctl.Name, ctl.Key)
		for i, lang := range slices.Sorted(maps.Keys(ctl.Label)) {
			if i > 0 {
				b.WriteString(", ")
			}
			fmt.Fprintf(b, "%q: %q", lang, ctl.Label[lang])
		}
		fmt.Fprintf(b, "}, Description: %q},\n", ctl.Description)
	}
	b.WriteString("},\n},\n")
}

// goClasses renders an element's channel classes, sorted by channel.
func goClasses(classes map[string]registry.ChannelClass) string {
	var b strings.Builder
	b.WriteString("[]ChannelClass{")
	for i, name := range slices.Sorted(maps.Keys(classes)) {
		c := classes[name]
		if i > 0 {
			b.WriteString(", ")
		}
		fmt.Fprintf(&b, "{Channel: %q, Class: Class%s", name, strings.ToUpper(c.Class[:1])+c.Class[1:])
		if c.Mapping != "" {
			fmt.Fprintf(&b, ", Mapping: %q", c.Mapping)
		}
		if c.Input != "" {
			fmt.Fprintf(&b, ", Input: %q", c.Input)
		}
		if c.Reason != "" {
			fmt.Fprintf(&b, ", Reason: %q", c.Reason)
		}
		b.WriteString("}")
	}
	b.WriteString("}")
	return b.String()
}

// mdClasses describes an element's class on each text channel in one line.
func mdClasses(channels []*registry.Channel, classes map[string]registry.ChannelClass) string {
	parts := make([]string, 0, len(channels))
	for _, ch := range channels {
		c := classes[ch.Channel]
		s := ch.Title + " " + c.Class
		switch {
		case c.Input != "":
			s += " → input (" + c.Input + ")"
		case c.Mapping != "":
			s += " → " + c.Mapping
		case c.Reason != "":
			s += ": " + c.Reason
		}
		parts = append(parts, s)
	}
	return strings.Join(parts, " · ")
}
