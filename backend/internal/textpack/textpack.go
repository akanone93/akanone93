// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Package textpack makes the text pack of a published app: its translations
// by name, for use outside the app (ADR-0146). It reads them from the app's
// bundle, so a pack holds exactly the words that people are shown.
package textpack

import (
	"encoding/hex"
	"errors"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/confirm"
)

// ErrNone is for an app that has no words for the page of a secret. Its
// bundle does not name its translations.
var ErrNone = errors.New("textpack: the app has no translation key confirm-text.secrets, so its release has no text pack")

// Release is the name of a release in a pack and in what a person was shown:
// the digest of the bundle.
func Release(hash [32]byte) string { return "sha256:" + hex.EncodeToString(hash[:]) }

// Has says whether an app bundle names its translations.
func Has(b *bundle.Bundle) bool { return len(keyNames(b.Meta)) > 0 }

// Of returns the pack of an app bundle that the caller has verified.
func Of(b *bundle.Bundle) (confirm.Pack, error) {
	names := keyNames(b.Meta)
	if len(names) == 0 {
		return confirm.Pack{}, ErrNone
	}
	p := confirm.Pack{Release: Release(b.Hash), Texts: map[string]map[string]confirm.PackText{}, Words: map[string]confirm.PackWords{}}
	supported := map[string]bool{}
	for i := range b.Meta.SupportedLocalesLength() {
		tag := string(b.Meta.SupportedLocales(i))
		supported[tag] = true
		p.Languages = append(p.Languages, tag)
	}
	for _, s := range b.Sections {
		if s.Kind != bundle.SectionL10n {
			continue
		}
		if tag := strings.TrimRight(string(s.ID[:]), "\x00"); supported[tag] {
			add(p, tag, fbs.GetRootAsLocale(s.Data, 0), names)
		}
	}
	secrets, asks, negations := confirm.WordListKeys()
	for _, tag := range p.Languages {
		list := func(key string) []string { return confirm.WordList(p.Texts[key][tag].Text) }
		p.Words[tag] = confirm.PackWords{Secrets: list(secrets), Asks: list(asks), Negations: list(negations)}
	}
	return p, nil
}

func add(p confirm.Pack, tag string, l *fbs.Locale, names map[[2]uint64]string) {
	var m fbs.Message
	var id fbs.Uuid
	for i := range l.MessagesLength() {
		if !l.Messages(&m, i) || m.Key(&id) == nil {
			continue
		}
		name, ok := names[[2]uint64{id.Hi(), id.Lo()}]
		if !ok {
			continue
		}
		if p.Texts[name] == nil {
			p.Texts[name] = map[string]confirm.PackText{}
		}
		p.Texts[name][tag] = confirm.PackText{Text: string(m.Text())}
	}
}

// keyNames are the names of the translation keys by their identifiers.
func keyNames(m *fbs.Meta) map[[2]uint64]string {
	out := map[[2]uint64]string{}
	var s fbs.ChannelSettings
	var k fbs.TextKey
	var id fbs.Uuid
	for i := range m.ChannelsLength() {
		if !m.Channels(&s, i) {
			continue
		}
		for j := range s.TextKeysLength() {
			if s.TextKeys(&k, j) && k.Key(&id) != nil {
				out[[2]uint64{id.Hi(), id.Lo()}] = string(k.Name())
			}
		}
	}
	return out
}
