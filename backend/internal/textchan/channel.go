// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package textchan is the session engine of the text channels (ADR-0123): it
// keeps a conversation between a person and an app going from one reply to
// the next, on whichever instance the reply arrives. It is the same for every
// channel (CHN-028); what a channel's text looks like is its Channel's
// business, and what the app does is its Executor's.
package textchan

import (
	"context"

	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Run is a page session of the executor (package textrt).
type Run interface {
	// Screen is what the person sees now.
	Screen() screen.Screen
	// Reply applies the person's answer. A refused answer is no error: the
	// next Screen says what was wrong.
	Reply(ctx context.Context, r screen.Reply) error
	// Snapshot is everything needed to go on, without secrets and values
	// marked sensitive.
	Snapshot() ([]byte, error)
	// Release is the sequence of the release the run is pinned to (CHN-013).
	Release() int64
	// Settings are what the app says about its sessions on the channel.
	Settings() Settings
	// Interrupted is what to tell a person whose session ended in the middle
	// of a flow that had already changed something; empty when there is
	// nothing to tell (USSD-019).
	Interrupted() string
}

// Settings are an app's choices for its text sessions; they are part of the
// signed release.
type Settings struct {
	// FinishBySMS lets a call that outlives the budget go on without the
	// person, who gets the result as a message. Otherwise the call is
	// cancelled and the session ends (CHN-020).
	FinishBySMS bool
}

// StartOptions says how a run begins.
type StartOptions struct {
	// Entry is what was dialled: a plugin and optionally a page with its
	// parameters. An empty Plugin opens the app's home menu (USSD-014).
	Plugin, Page string
	Params       map[string]string
	// Rest is what was dialled after the entry, such as "2*500". It answers
	// the first screens as if it had been typed there.
	Rest string
	// Locale is the language the person has chosen, empty for none yet
	// (USSD-018).
	Locale string
	// Subject places the person in rollouts, experiments and flags: the
	// end-user ID, or the keyed hash of the number (CHN-023).
	Subject  string
	Identity textrt.Identity
}

// Executor opens and resumes runs of an app's releases.
type Executor interface {
	// Start opens a run on the release that serves the subject now.
	Start(ctx context.Context, app, environment string, o StartOptions, h textrt.Host) (Run, error)
	// Resume continues a run from its snapshot, on the release it is pinned
	// to; PLX-4502 when this runtime may not have that release any more.
	Resume(ctx context.Context, app, environment string, snapshot []byte, h textrt.Host) (Run, error)
}

// Budget is the room a channel has for one text.
type Budget struct {
	// Chars is the number of characters of a screen, by encoding name.
	Chars map[string]int
	// Items is the most choices on one screen.
	Items int
}

// Text is one message to the person.
type Text struct {
	Body string
	// Encoding is a name of the channel's encodings.
	Encoding string
	// Part is the part of the screen this is, from zero, and More says that
	// another follows.
	Part int
	More bool
	End  bool
	// Secret is there when Body is the pages of a secret, which the
	// institution's own gateway writes and takes (ADR-0146).
	Secret *screen.Secret
}

// Input is what a reply means: an answer to the screen, or a move to another
// part of it.
type Input struct {
	// Reply is nil when the person only moves to Part, or when the reply was
	// not understood and Invalid is set.
	Reply *screen.Reply
	Part  int
	// Invalid says that the reply means nothing on this screen; the same
	// part is shown again with an error line.
	Invalid bool
}

// Channel turns screens into text and text into replies. It is pure: the
// same screen, part and budget give the same text (USSD-015, USSD-016).
type Channel interface {
	// Key is the channel's key in the registry.
	Key() string
	// Render returns the part-th text of s. A part beyond the last one is
	// the last one.
	Render(s screen.Screen, part int, b Budget) (Text, error)
	// Parse reads what the person sent while the part-th text of s was
	// shown.
	Parse(s screen.Screen, part int, b Budget, sent string) Input
}
