// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Package confirm is the general form of what a person confirms: codes and
// values in one canonical object, without a sentence and without a language
// (ADR-0145). It reads and writes that object, says which words of a plugin's
// translations it needs, and makes the bytes that are signed.
//
// The conformance vectors are schema/testdata/confirmation/vectors.json; the
// runtime and every other implementation reads the same ones.
package confirm

import (
	"bytes"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// Version is the only version of the form.
const Version = "1"

// depth is the nesting of the form: the object, its rows, a row.
const depth = 3

// ErrForm is the cause of every refusal. No error holds a value of the
// content, which may be about a person.
var ErrForm = errors.New("not a confirmation")

func refuse(what string) error { return fmt.Errorf("%w: %s", ErrForm, what) }

// Row is one fact, in the order in which it is shown.
type Row struct {
	Key   string `json:"key"`
	Type  Type   `json:"type"`
	Value string `json:"value"`
}

// Content is what a person confirms. Only Parse and Canonical say whether it
// has the right form.
type Content struct {
	// Act is the code of what happens.
	Act string
	// Rows are the facts, all of which are shown.
	Rows []Row
	// Ref names what the confirmation belongs to. Whoever acts on a
	// confirmation uses each reference once.
	Ref string
	// For names the one for whom somebody else confirms; empty for oneself.
	For string
	// Hash is the SHA-256 of a document that belongs to it, in base64url
	// without padding; empty without one.
	Hash string
	// Until is the moment after which the confirmation is void.
	Until string
}

// wire is the canonical object. Members without a value are left out.
type wire struct {
	V     *string `json:"v"`
	Act   *string `json:"act"`
	Rows  *[]Row  `json:"rows"`
	Ref   *string `json:"ref"`
	For   *string `json:"for,omitempty"`
	Hash  *string `json:"hash,omitempty"`
	Until *string `json:"until"`
}

// Limits bound a content (LIM-001).
type Limits struct{ Rows, Bytes int }

// Parse reads a content and refuses every other form of the same facts: another
// order, spelling or member, and a value that is not in the form of its type.
// So two contents are the same exactly when their bytes are.
func Parse(data []byte, most Limits) (Content, error) {
	if len(data) > most.Bytes {
		return Content{}, refuse("it is too long")
	}
	canonical, err := jcs.Canonicalize(data, depth)
	if err != nil || !bytes.Equal(canonical, data) {
		return Content{}, refuse("it is not canonical JSON")
	}
	var w wire
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if dec.Decode(&w) != nil {
		return Content{}, refuse("a member is unknown or no text")
	}
	if w.V == nil || *w.V != Version || w.Act == nil || w.Rows == nil || w.Ref == nil || w.Until == nil {
		return Content{}, refuse("a member is missing or the version is unknown")
	}
	if (w.For != nil && *w.For == "") || (w.Hash != nil && *w.Hash == "") {
		return Content{}, refuse("a member is empty")
	}
	c := Content{Act: *w.Act, Rows: *w.Rows, Ref: *w.Ref, For: text(w.For), Hash: text(w.Hash), Until: *w.Until}
	if err := c.check(most); err != nil {
		return Content{}, err
	}
	// The decoder ignores the case of a member's name; the bytes do not.
	if again, err := c.write(); err != nil || !bytes.Equal(again, data) {
		return Content{}, refuse("it is not canonical JSON")
	}
	return c, nil
}

func text(s *string) string {
	if s == nil {
		return ""
	}
	return *s
}

// End returns the moment after which the content cannot be confirmed.
func (c Content) End() (time.Time, error) {
	at, err := time.Parse(time.RFC3339, c.Until)
	if err != nil {
		return time.Time{}, refuse("the end is no moment")
	}
	return at, nil
}

// Canonical returns the bytes of a content, which are what is signed.
func (c Content) Canonical(most Limits) ([]byte, error) {
	if err := c.check(most); err != nil {
		return nil, err
	}
	out, err := c.write()
	if err != nil {
		return nil, err
	}
	if len(out) > most.Bytes {
		return nil, refuse("it is too long")
	}
	return out, nil
}

func (c Content) write() ([]byte, error) {
	version, rows := Version, c.Rows
	if rows == nil {
		rows = []Row{}
	}
	w := wire{V: &version, Act: &c.Act, Rows: &rows, Ref: &c.Ref, Until: &c.Until}
	if c.For != "" {
		w.For = &c.For
	}
	if c.Hash != "" {
		w.Hash = &c.Hash
	}
	raw, err := json.Marshal(w)
	if err != nil {
		return nil, refuse("it cannot be written")
	}
	out, err := jcs.Canonicalize(raw, depth)
	if err != nil {
		return nil, refuse("a text is not valid Unicode")
	}
	return out, nil
}

func (c Content) check(most Limits) error {
	switch {
	case !isCode(c.Act):
		return refuse("the act is no code")
	case len(c.Rows) > most.Rows:
		return refuse("it has too many rows")
	case !isName(c.Ref) || (c.For != "" && !isName(c.For)):
		return refuse("a reference has another form")
	case c.Hash != "" && !isHash(c.Hash):
		return refuse("the hash is no SHA-256")
	case !isInstant(c.Until):
		return refuse("the end is no instant")
	}
	seen := map[string]bool{}
	for i, r := range c.Rows {
		if !isCode(r.Key) || seen[r.Key] {
			return refuse(fmt.Sprintf("row %d has no key of its own", i+1))
		}
		seen[r.Key] = true
		if !r.Type.Accepts(r.Value) {
			return refuse(fmt.Sprintf("the value of row %d is not in the form of its type", i+1))
		}
	}
	return nil
}

// Words are the keys of the translations that a content needs: its title, the
// label of every row, and the word of every code.
func (c Content) Words() []string {
	out := []string{TitleKey(c.Act)}
	for _, r := range c.Rows {
		out = append(out, LabelKey(r.Key))
		if w := r.Code(); w != "" {
			out = append(out, WordKey(r.Key, w))
		}
	}
	return out
}

// Code is the code in a row's value that a translation says in words, or
// nothing.
func (r Row) Code() string {
	switch r.Type {
	case TypeCode:
		return r.Value
	case TypeSchedule:
		rhythm, _, _ := strings.Cut(r.Value, ";")
		return rhythm
	default:
		return ""
	}
}

// wordKey joins codes to a translation key. A key has no underscore, so each is
// written as a hyphen; a code has no hyphen, so two codes never share a key.
func wordKey(codes ...string) string {
	return "confirm." + strings.ReplaceAll(strings.Join(codes, "."), "_", "-")
}

// TitleKey is the translation key of an act's title.
func TitleKey(act string) string { return wordKey(act) }

// LabelKey is the translation key of a row's label.
func LabelKey(key string) string { return wordKey(key) }

// WordKey is the translation key of the word for a code in a row.
func WordKey(key, code string) string { return wordKey(key, code) }

// Line is a row as it stands on the screen.
type Line struct {
	Label string `json:"label"`
	Value string `json:"value"`
}

// Lines returns the hash of what was read: the title, then for each row its
// label and its value, each on a line of its own, joined by line feeds, in
// UTF-8. They are in the form NFC because the words are (the compiler refuses
// others) and the values are (Type.Accepts).
func Lines(title string, rows []Line) [sha256.Size]byte {
	all := []string{title}
	for _, r := range rows {
		all = append(all, r.Label, r.Value)
	}
	return sha256.Sum256([]byte(strings.Join(all, "\n")))
}

// Shown says what a person has seen a content as.
type Shown struct {
	// Release is the digest of the plugin's release.
	Release string `json:"release"`
	// Language is the tag of the language it was shown in (BCP 47).
	Language string `json:"language"`
	// Lines is the hash of the lines, in base64url without padding.
	Lines string `json:"lines"`
}

// Canonical returns the bytes of what was shown.
func (s Shown) Canonical() ([]byte, error) {
	if !isName(s.Release) || !isLanguage(s.Language) || !isHash(s.Lines) {
		return nil, refuse("what was shown has another form")
	}
	raw, err := json.Marshal(s)
	if err != nil {
		return nil, refuse("what was shown cannot be written")
	}
	return jcs.Canonicalize(raw, 1) //nolint:wrapcheck // three short texts of plain letters
}

// ParseShown reads the canonical bytes of what was shown.
func ParseShown(data []byte) (Shown, error) {
	var s Shown
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if dec.Decode(&s) != nil {
		return Shown{}, refuse("what was shown has another form")
	}
	if again, err := s.Canonical(); err != nil || !bytes.Equal(again, data) {
		return Shown{}, refuse("what was shown has another form")
	}
	return s, nil
}

// ChallengeSize is the length of a challenge.
const ChallengeSize = 32

// Challenge computes the challenge of an operation whose application checks
// the confirmation itself. purpose and application come from the configuration
// of the app, and tie a signature to one use and one application.
func Challenge(purpose, application string, content []byte) [ChallengeSize]byte {
	return sha256.Sum256(bytes.Join([][]byte{[]byte(purpose), []byte(application), content}, []byte{0}))
}

// SignedSize is the length of the signed bytes.
const SignedSize = ChallengeSize + 2*sha256.Size

// Signed returns the bytes that the key of the phone signs with ES256: the
// challenge, the hash of the content and the hash of what was shown.
func Signed(challenge [ChallengeSize]byte, content, shown []byte) [SignedSize]byte {
	var out [SignedSize]byte
	c, s := sha256.Sum256(content), sha256.Sum256(shown)
	copy(out[:], challenge[:])
	copy(out[ChallengeSize:], c[:])
	copy(out[ChallengeSize+sha256.Size:], s[:])
	return out
}

// Hash writes a SHA-256 as the form writes it.
func Hash(sum [sha256.Size]byte) string { return base64.RawURLEncoding.EncodeToString(sum[:]) }
