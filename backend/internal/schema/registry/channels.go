// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package registry

import "slices"

// ChannelUSSD is the key of the USSD channel.
const ChannelUSSD = "ussd"

// Channel is a text channel an app can be used through (CHN-002, ADR-0123).
type Channel struct {
	// Key names the channel in descriptors and documents.
	Key string
	// ID is the permanent ID the bundle encodes (BND-011).
	ID          uint32
	Phase       string
	Title       string
	Description string
	Encodings   []Encoding
	Controls    []Control
}

// Encoding is a character encoding of a channel's screens; Limit is the key
// of the limit that holds its budget (LIM-001).
type Encoding struct{ Name, Limit, Description string }

// Control is a reply every screen of a channel understands. Label holds its
// text by language; "en" is always present.
type Control struct {
	Name        string
	Key         string
	Label       map[string]string
	Description string
}

// Class says how a text channel treats a widget or an action.
type Class uint8

// The classes of CHN-002.
const (
	// ClassNative runs the element as it is.
	ClassNative Class = iota + 1
	// ClassSilent drops the element and keeps its children.
	ClassSilent
	// ClassMapped replaces the element with an automatic equivalent.
	ClassMapped
	// ClassBlocked needs a developer decision before a plugin is published.
	ClassBlocked
)

// What an element becomes on a text channel (CHN-003).
const (
	MappingChoice         = "choice"
	MappingInput          = "input"
	MappingLineNextScreen = "line-next-screen"
	MappingMenu           = "menu"
	MappingOption         = "option"
	MappingPagedText      = "paged-text"
	MappingPINStep        = "pin-step"
	MappingSCA            = "sca"
	MappingScreen         = "screen"
	MappingSMSContent     = "sms-content"
	MappingSMSLink        = "sms-link"
	MappingText           = "text"
	MappingTitle          = "title"
)

// The kinds of typed input (USSD-017).
const (
	InputAmount = "amount"
	InputDate   = "date"
	InputIBAN   = "iban"
	InputNumber = "number"
	InputOTP    = "otp"
	InputPhone  = "phone"
	InputPIN    = "pin"
	InputSecret = "secret"
	InputText   = "text"
)

// ChannelClass is an element's class on one text channel.
type ChannelClass struct {
	Channel string
	Class   Class
	// Mapping is what the element becomes on a screen; empty for silent and
	// blocked elements, and for native ones that show nothing themselves.
	Mapping string
	// Input is the kind of a MappingInput.
	Input string
	// Reason says why the channel cannot run a blocked element.
	Reason string
}

// Channels returns every text channel, sorted by key.
func Channels() []Channel { return slices.Clone(channels[:]) }

// LookupChannel returns the text channel with the given key.
func LookupChannel(key string) (Channel, bool) {
	return lookup(channels[:], key, func(c *Channel) string { return c.Key })
}

// On returns the widget's class on the channel. Every registered channel has
// one; an unknown channel blocks everything.
func (w *Widget) On(channel string) ChannelClass { return classOn(w.Channels, channel) }

// On returns the action's class on the channel.
func (a *Action) On(channel string) ChannelClass { return classOn(a.Channels, channel) }

func classOn(classes []ChannelClass, channel string) ChannelClass {
	for _, c := range classes {
		if c.Channel == channel {
			return c
		}
	}
	return ChannelClass{Channel: channel, Class: ClassBlocked, Reason: "The channel is unknown."}
}
