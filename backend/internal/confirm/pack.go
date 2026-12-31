// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package confirm

import (
	"bytes"
	"encoding/json"
	"io"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// The translation keys of a page with a secret. The words of codes are those of
// the sheet (WordKey).
const (
	moreKey      = "confirm-text.more"
	secretsKey   = "confirm-text.secrets"
	asksKey      = "confirm-text.asks"
	negationsKey = "confirm-text.negations"
)

func pageKey(part, code string) string {
	return "confirm-text." + part + "." + strings.ReplaceAll(code, "_", "-")
}

// PageTitleKey is the key of what stands before the rows of an act on a page.
// The translation may be missing.
func PageTitleKey(act string) string { return pageKey("act", act) }

// PageAskKey is the key of the request for the secret, the end of the page.
func PageAskKey(act string) string { return pageKey("ask", act) }

// PageRowKey is the key of a row: a text that holds {v} once.
func PageRowKey(key string) string { return pageKey("row", key) }

// PageMoreKey is the key of the choice that leads to the second page.
func PageMoreKey() string { return moreKey }

// WordListKeys are the keys of the lists of words of a language: those that
// name a secret, those that ask, and those that say no. Commas divide a list.
func WordListKeys() (secrets, asks, negations string) { return secretsKey, asksKey, negationsKey }

// WordList reads a list of words.
func WordList(s string) []string {
	out := []string{}
	for w := range strings.SplitSeq(s, ",") {
		if w = strings.TrimSpace(w); w != "" {
			out = append(out, w)
		}
	}
	return out
}

// PackText is a text in one language.
type PackText struct {
	// Text is in ICU MessageFormat.
	Text string `json:"text"`
	// Draft marks a translation that nobody has approved. A published release
	// holds none; the member is there so that a reader need not assume it.
	Draft bool `json:"draft"`
}

// PackWords are the words by which a reader finds a page or a message that asks
// for a secret.
type PackWords struct {
	Secrets   []string `json:"secrets"`
	Asks      []string `json:"asks"`
	Negations []string `json:"negations"`
	Draft     bool     `json:"draft"`
}

// Pack is the text pack of a published release: every translation, for use
// outside the app (CR-0007).
type Pack struct {
	// Release is the digest of the bundle, "sha256:" and small hexadecimal
	// digits, as Shown names it.
	Release   string                         `json:"release"`
	Languages []string                       `json:"languages"`
	Texts     map[string]map[string]PackText `json:"texts"`
	Words     map[string]PackWords           `json:"words"`
}

// packDepth bounds the nesting of a pack.
const packDepth = 4

// packSignature is the text before the bytes of a pack in what is signed, so
// that a signature over a pack is never one over anything else.
const packSignature = "plux/text-pack/v1\x00"

// SignedPack returns the bytes that the signature of a pack covers.
func SignedPack(pack []byte) []byte { return append([]byte(packSignature), pack...) }

// Canonical returns the bytes of a pack.
func (p Pack) Canonical() ([]byte, error) {
	if err := p.check(); err != nil {
		return nil, err
	}
	raw, err := json.Marshal(p)
	if err != nil {
		return nil, refuse("a text pack cannot be written")
	}
	return jcs.Canonicalize(raw, packDepth) //nolint:wrapcheck // checked above
}

// ParsePack reads the canonical bytes of a pack of at most most bytes. It says
// nothing of who made it: the caller has checked the signature.
func ParsePack(data []byte, most int) (Pack, error) {
	if len(data) > most {
		return Pack{}, refuse("a text pack is too large")
	}
	var p Pack
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if dec.Decode(&p) != nil {
		return Pack{}, refuse("a text pack has another form")
	}
	if _, err := dec.Token(); err != io.EOF { //nolint:errorlint // the decoder returns it bare
		return Pack{}, refuse("a text pack has another form")
	}
	if again, err := p.Canonical(); err != nil || !bytes.Equal(again, data) {
		return Pack{}, refuse("a text pack has another form")
	}
	return p, nil
}

func (p Pack) check() error {
	if !isName(p.Release) || len(p.Languages) == 0 || p.Texts == nil || p.Words == nil {
		return refuse("a text pack lacks its release, its languages or its texts")
	}
	for i, tag := range p.Languages {
		if !isLanguage(tag) || slices.Contains(p.Languages[:i], tag) {
			return refuse("a text pack names a language twice or in another form")
		}
	}
	for _, texts := range p.Texts {
		for tag := range texts {
			if !slices.Contains(p.Languages, tag) {
				return refuse("a text pack holds a language that it does not name")
			}
		}
	}
	for tag, w := range p.Words {
		if !slices.Contains(p.Languages, tag) || w.Secrets == nil || w.Asks == nil || w.Negations == nil {
			return refuse("a text pack holds words of a language in another form")
		}
	}
	return nil
}

// text is a translation that may be shown.
func (p Pack) text(key, language string) (string, bool) {
	t, ok := p.Texts[key][language]
	return t.Text, ok && !t.Draft
}

// Page takes the words of a content from the pack. There is no other language
// in the place of a missing one: the page would not be the one that was asked
// for.
func (p Pack) Page(c Content, language string) (PageWords, error) {
	out := PageWords{Rows: map[string]string{}, Codes: map[string]string{}}
	need := func(key string) (string, error) {
		t, ok := p.text(key, language)
		if !ok {
			return "", refuse("the text pack lacks " + key + " in the language of the page")
		}
		return t, nil
	}
	var err error
	out.Title, _ = p.text(PageTitleKey(c.Act), language)
	if out.Ask, err = need(PageAskKey(c.Act)); err != nil {
		return PageWords{}, err
	}
	if out.More, err = need(moreKey); err != nil {
		return PageWords{}, err
	}
	for _, r := range c.Rows {
		if out.Rows[r.Key], err = need(PageRowKey(r.Key)); err != nil {
			return PageWords{}, err
		}
		w := r.Code()
		if w == "" {
			continue
		}
		if out.Codes[WordKey(r.Key, w)], err = need(WordKey(r.Key, w)); err != nil {
			return PageWords{}, err
		}
	}
	return out, nil
}

// Secrets are the words of every language that name a secret. A page may show
// one in another language than its own.
func (p Pack) Secrets() []string {
	var out []string
	for _, w := range p.Words {
		out = append(out, w.Secrets...)
	}
	slices.Sort(out)
	return slices.Compact(out)
}
