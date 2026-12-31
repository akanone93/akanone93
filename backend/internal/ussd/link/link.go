// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package link is what the USSD gateway of an institution and the ussd role say
// to each other (CR-0007, docs/reference/ussd-gateway.md §3): one JSON object in
// each direction over HTTPS, with a certificate on both sides.
//
// The gateway asks and the role answers. No member of a request holds what a
// person typed for a secret; a request has either a text or a sealed secret.
package link

import (
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"regexp"
	"time"
)

// Version is the version of the link.
const Version = 1

// MaxBytes bounds a message in either direction: a content of the largest size
// and a page beside it.
const MaxBytes = 64 << 10

// Kind is what happened to a session.
type Kind string

// The kinds of events.
const (
	Begin    Kind = "begin"
	Continue Kind = "continue"
	// Secret is a reply to a page with a secret; Sealed holds it.
	Secret Kind = "secret"
	End    Kind = "end"
	Abort  Kind = "abort"
)

// Sealed is a typed secret as the gateway passes it on.
type Sealed struct {
	// Envelope is the canonical envelope and Statement the gateway's word for
	// it (package sealed).
	Envelope  string `json:"envelope"`
	Statement string `json:"statement"`
}

// Event is a request of the gateway.
type Event struct {
	V    int  `json:"v"`
	Kind Kind `json:"kind"`
	// Session is the gateway's own ID, which nobody can guess.
	Session  string `json:"session"`
	Sequence uint64 `json:"sequence"`
	MSISDN   string `json:"msisdn,omitempty"`
	// ShortCode and SubCode are those of Begin.
	ShortCode string `json:"shortCode,omitempty"`
	SubCode   string `json:"subCode,omitempty"`
	// Text is the reply to an ordinary page.
	Text    string `json:"text,omitempty"`
	Network string `json:"network,omitempty"`
	// Start is the gateway's statement that the number has dialled, on Begin.
	Start  string    `json:"start,omitempty"`
	Sealed *Sealed   `json:"sealed,omitempty"`
	At     time.Time `json:"at"`
}

// Step asks the gateway for a secret. The gateway writes the page itself from
// the content and compares it with the text of the reply.
type Step struct {
	// Content is the canonical content (package confirm).
	Content  string `json:"content"`
	Language string `json:"language"`
	Release  string `json:"release"`
	// Challenge is that of the confirmation, in base64url without padding.
	Challenge string `json:"challenge"`
	// Nonce and ID are those the application gave.
	Nonce string `json:"nonce"`
	ID    string `json:"id,omitempty"`
}

// Reply is the answer of the role.
type Reply struct {
	V    int    `json:"v"`
	Text string `json:"text"`
	End  bool   `json:"end"`
	// Step is there when the text is the pages of a secret, joined by a line
	// feed.
	Step *Step `json:"step,omitempty"`
}

// ErrForm is every message of another form.
var ErrForm = errors.New("link: the message has another form")

var (
	sessionForm = regexp.MustCompile(`^[A-Za-z0-9_-]{22,64}$`)
	numberForm  = regexp.MustCompile(`^\+[1-9][0-9]{6,14}$`)
	codeForm    = regexp.MustCompile(`^[0-9]{1,10}$`)
)

// Check refuses an event that says two things or too little.
func (e Event) Check() error {
	begins := e.Kind == Begin
	switch {
	case e.V != Version, !sessionForm.MatchString(e.Session), e.At.IsZero(), e.Sequence == 0,
		e.MSISDN != "" && !numberForm.MatchString(e.MSISDN),
		begins != (e.ShortCode != "" && e.Start != "" && e.MSISDN != ""),
		begins && !codeForm.MatchString(e.ShortCode),
		!begins && (e.SubCode != "" || e.ShortCode != "" || e.Start != ""),
		(e.Kind == Secret) != (e.Sealed != nil),
		e.Kind != Continue && e.Text != "":
		return ErrForm
	}
	switch e.Kind {
	case Begin, Continue, End, Abort:
		return nil
	case Secret:
		if e.Sealed.Envelope == "" || e.Sealed.Statement == "" {
			return ErrForm
		}
		return nil
	}
	return ErrForm
}

// Check refuses a reply that the gateway could not act on.
func (r Reply) Check() error {
	s := r.Step
	if r.V != Version || s != nil && (r.End || r.Text == "" || s.Content == "" || s.Language == "" || s.Release == "" || s.Challenge == "" || s.Nonce == "") {
		return ErrForm
	}
	return nil
}

// Decode reads one message of at most MaxBytes without unknown members.
func Decode(r io.Reader, v interface{ Check() error }) error {
	data, err := io.ReadAll(io.LimitReader(r, MaxBytes+1))
	if err != nil || len(data) > MaxBytes {
		return ErrForm
	}
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if dec.Decode(v) != nil || dec.InputOffset() != int64(len(bytes.TrimRight(data, " \r\n\t"))) {
		return ErrForm
	}
	return v.Check() //nolint:wrapcheck // ErrForm of this package
}
