// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package securegw

import (
	"crypto/sha256"
	"encoding/base64"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/ussd/link"
	"github.com/nightCode42/plux3/backend/internal/ussd/sealed"
)

// refusal says why a page was not sent. It is a label of a metric and stands in
// the log; it never holds a text.
type refusal string

// The reasons.
const (
	refusedWord     refusal = "asks_for_a_secret"
	refusedForm     refusal = "content_form"
	refusedRelease  refusal = "release_not_approved"
	refusedWords    refusal = "words_missing"
	refusedChanged  refusal = "page_differs"
	refusedExpired  refusal = "content_expired"
	refusedTries    refusal = "too_many_tries"
	refusedLetters  refusal = "operator_shows_gsm7_only"
	refusedUnsealed refusal = "not_sealed"
)

// pending is a secret that the gateway is asking for.
type pending struct {
	pages   []string
	at      int
	tries   int
	binding sealed.Binding
}

// secretPage writes the pages of a step and compares them with what the role
// wants to show.
func (g *Gate) secretPage(session, shown string, s *link.Step) (*pending, refusal) {
	c, err := confirm.Parse([]byte(s.Content), g.o.Content)
	if err != nil {
		return nil, refusedForm
	}
	if end, err := c.End(); err != nil || !g.o.Now().Before(end) {
		return nil, refusedExpired
	}
	pack, ok := g.o.Shelf.pack(s.Release)
	if !ok {
		return nil, refusedRelease
	}
	words, err := pack.Page(c, s.Language)
	if err != nil {
		return nil, refusedWords
	}
	pages, err := confirm.Pages(c, words)
	if err != nil {
		return nil, refusedWords
	}
	if strings.Join(pages, "\n") != shown {
		return nil, refusedChanged
	}
	challenge, err := base64.RawURLEncoding.Strict().DecodeString(s.Challenge)
	if err != nil || len(challenge) != confirm.ChallengeSize {
		return nil, refusedForm
	}
	seen, err := confirm.Shown{Release: s.Release, Language: s.Language, Lines: confirm.Hash(confirm.PageLines(pages))}.Canonical()
	if err != nil {
		return nil, refusedForm
	}
	signed := confirm.Signed([confirm.ChallengeSize]byte(challenge), []byte(s.Content), seen)
	return &pending{pages: pages, binding: sealed.Binding{
		Application: g.o.Application, Session: session, ID: s.ID, Nonce: s.Nonce, Bound: sha256.Sum256(signed[:]),
	}}, ""
}

// The replies that the gateway understands on a page with a secret. No other
// reply leaves it unsealed.
const (
	replyBack = "0"
	replyNext = "1"
)

// maxTries is how often a page is shown again for a reply that cannot be a
// secret.
const maxTries = 3

// answer is what a reply to a page with a secret means.
type answer uint8

const (
	answerAgain answer = iota
	answerBack
	answerSecret
)

// read takes a reply to the pages of a secret.
func (p *pending) read(text string, shortest, longest int) answer {
	text = strings.TrimSpace(text)
	switch {
	case text == replyBack:
		return answerBack
	case p.at < len(p.pages)-1:
		if text == replyNext {
			p.at++
		} else {
			p.tries++
		}
		return answerAgain
	case digits(text, shortest, longest):
		return answerSecret
	}
	p.tries++
	return answerAgain
}

func digits(s string, shortest, longest int) bool {
	if len(s) < shortest || len(s) > longest {
		return false
	}
	for i := range len(s) {
		if s[i] < '0' || s[i] > '9' {
			return false
		}
	}
	return true
}

// repeatWindow is how long the same reply without a number counts as delivered
// twice.
const repeatWindow = 5 * time.Second
