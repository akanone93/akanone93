// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package textpack_test

import (
	"errors"
	"slices"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textpack"
	"github.com/nightCode42/plux3/backend/internal/textpack/textpacktest"
)

func open(t *testing.T, words map[string]map[string]string) *bundle.Bundle {
	t.Helper()
	res := compiler.Compile(textpacktest.Project(t, words), compiler.DefaultOptions())
	if res.App == nil {
		for _, d := range res.Diagnostics {
			t.Log(d.String())
		}
		t.Fatal("the app does not compile")
	}
	b, err := bundle.Read(res.App.Data, bundle.ReadOptions{Limits: limits.Defaults(), Supports: func(string) bool { return true }})
	if err != nil {
		t.Fatal(err)
	}
	return b
}

// Verifies: USSD-021.
//
// The pack of a release holds every text of its bundle under its name, and from
// it the gateway writes the pages in each language.
func TestPackOfARelease_USSD_021(t *testing.T) {
	t.Parallel()
	b := open(t, textpacktest.Words())
	if !textpack.Has(b) {
		t.Fatal("the bundle does not name its texts")
	}
	pack, err := textpack.Of(b)
	if err != nil {
		t.Fatal(err)
	}
	if pack.Release != textpack.Release(b.Hash) || !slices.Equal(pack.Languages, []string{"en", "de"}) {
		t.Errorf("the pack is of %s in %v", pack.Release, pack.Languages)
	}
	for tag, words := range textpacktest.Words() {
		for name, want := range words {
			if got := pack.Texts[name][tag]; got.Text != want || got.Draft {
				t.Errorf("%s in %s is %+v, want %q", name, tag, got, want)
			}
		}
	}
	if w := pack.Words["en"]; !slices.Equal(w.Secrets, []string{"code", "pin"}) || !slices.Equal(w.Asks, []string{"enter"}) || !slices.Equal(w.Negations, []string{"never"}) {
		t.Errorf("the lists of words are %+v", w)
	}
	raw, err := pack.Canonical()
	if err != nil {
		t.Fatal(err)
	}
	again, err := confirm.ParsePack(raw, 1<<20)
	if err != nil {
		t.Fatal(err)
	}
	c := confirm.Content{Act: "archive_delete", Rows: []confirm.Row{{Key: "name", Type: confirm.TypeText, Value: "Q3"}, {Key: "state", Type: confirm.TypeCode, Value: "in_use"}}}
	words, err := again.Page(c, "de")
	if err != nil {
		t.Fatal(err)
	}
	pages, err := confirm.Pages(c, words)
	if want := "Archiv löschen Q3. Es ist in Gebrauch. Code eingeben. 0 Zurück"; err != nil || !slices.Equal(pages, []string{want}) {
		t.Errorf("the pages are %q (%v), want %q", pages, err, want)
	}
}

// Verifies: USSD-021.
//
// An app that has no words for the page of a secret has no pack.
func TestNoPackWithoutWords_USSD_021(t *testing.T) {
	t.Parallel()
	words := textpacktest.Words()
	for tag := range words {
		delete(words[tag], "confirm-text.secrets")
	}
	b := open(t, words)
	if _, err := textpack.Of(b); textpack.Has(b) || !errors.Is(err, textpack.ErrNone) {
		t.Errorf("there is a pack: %v", err)
	}
}
