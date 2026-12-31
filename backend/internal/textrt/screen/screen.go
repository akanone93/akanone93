// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package screen is the screen model of text channels (ADR-0123): what a
// page asks of a person at one moment, before any channel has cut it to its
// size. The executor (package textrt) produces it, a channel's renderer turns
// it into text, and the reply comes back as a Reply. It knows nothing of
// USSD, of widgets or of sessions (CHN-028).
package screen

// Screen is one state of a page.
//
// A page with several inputs asks for them one after another in reading
// order, each with the text that stands between it and the previous one
// (USSD-015); the choices of the page follow when every input has a value.
type Screen struct {
	// Title is the first line: the page's title for the channel.
	Title string
	// Error explains why the last reply was refused; the prompt is the same
	// as before (USSD-017).
	Error string
	// Body is the text above the prompt, in reading order.
	Body []Block
	// Prompt is what the person is asked; nil on a screen that only informs.
	Prompt *Prompt
	// Locale is the BCP 47 tag the texts are in; it selects the labels of the
	// channel's controls.
	Locale string
	// CanBack and CanHome say which controls lead somewhere.
	CanBack, CanHome bool
	// Secret is there when the institution's own gateway writes the screen and
	// takes what is typed (ADR-0146). Nothing but it is then shown.
	Secret *Secret
	// End closes the session once the screen is shown.
	End bool
	// Labels are the app's own labels of the controls, by control name;
	// absent names have the channel's label (USSD-015).
	Labels map[string]string
}

// Secret is a page on which the institution's own gateway asks for a secret.
// The pages are what it will write itself; it compares.
type Secret struct {
	Content   string   `json:"content"`
	Language  string   `json:"language"`
	Release   string   `json:"release"`
	Challenge string   `json:"challenge"`
	Nonce     string   `json:"nonce"`
	ID        string   `json:"id,omitempty"`
	Pages     []string `json:"pages"`
}

// Sealed is a secret as that gateway passes it on: an envelope that only the
// institution's application opens, and the gateway's statement that it was
// typed.
type Sealed struct{ Envelope, Statement string }

// String keeps both out of every formatted value (SEC-092).
func (Sealed) String() string { return "sealed" }

// GoString does the same for %#v.
func (Sealed) GoString() string { return "sealed" }

// Block is a piece of text.
type Block struct {
	Kind BlockKind
	Text string
}

// BlockKind is what a block is, for a renderer that can tell them apart.
type BlockKind uint8

// The kinds of blocks.
const (
	// BlockText is a paragraph.
	BlockText BlockKind = iota
	// BlockHeading starts a group.
	BlockHeading
	// BlockItem is one row of a list that cannot be chosen.
	BlockItem
	// BlockNotice is a warning the channel adds, such as that a PIN is
	// visible while it is typed (USSD-039). It is never cut off.
	BlockNotice
)

// PromptKind is the kind of a prompt.
type PromptKind uint8

// The kinds of prompts.
const (
	// PromptChoice asks for one of Choices.
	PromptChoice PromptKind = iota + 1
	// PromptInput asks for a typed value.
	PromptInput
	// PromptSecret asks for a PIN or another secret. The reply goes to the
	// request that seals it and nowhere else (USSD-021).
	PromptSecret
)

// Prompt is the one thing a screen asks for.
type Prompt struct {
	Kind PromptKind
	// Label introduces an input; empty for a list of choices.
	Label string
	// Input is the kind of the typed value: a value of the registry's
	// channel inputs (USSD-017).
	Input string
	// Hint is an example or a limit shown after the label.
	Hint string
	// Optional lets the person skip the input.
	Optional bool
	// Choices are the options in order.
	Choices []Choice
}

// Choice is an option of a prompt.
type Choice struct {
	Label string
	// Selected marks the current value of a choice between values.
	Selected bool
}

// ReplyKind is what a person's reply means on the screen it answers.
type ReplyKind uint8

// The kinds of replies.
const (
	// ReplyChoice selects Choices[Index].
	ReplyChoice ReplyKind = iota + 1
	// ReplyText is what was typed for an input.
	ReplyText
	// ReplySecret is what was typed for a secret. Text holds it for this one
	// call.
	ReplySecret
	// ReplyBack leaves the screen.
	ReplyBack
	// ReplyHome returns to the home menu.
	ReplyHome
	// ReplySkip leaves an optional input empty.
	ReplySkip
	// ReplyContinue acknowledges a screen without a prompt.
	ReplyContinue
)

// Reply is a person's answer to a screen.
type Reply struct {
	Kind  ReplyKind
	Index int
	Text  string
	// Sealed is there in the place of Text when the institution's own
	// gateway took the secret.
	Sealed *Sealed
}

// GoString keeps a secret out of every formatted value (SEC-092).
func (r Reply) GoString() string { return r.String() }

// String describes the reply without what was typed (SEC-092).
func (r Reply) String() string {
	switch r.Kind {
	case ReplyChoice:
		return "choice"
	case ReplyText:
		return "text"
	case ReplySecret:
		return "secret"
	case ReplyBack:
		return "back"
	case ReplyHome:
		return "home"
	case ReplySkip:
		return "skip"
	case ReplyContinue:
		return "continue"
	}
	return "none"
}
