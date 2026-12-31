// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"slices"
	"strconv"
	"strings"

	flatbuffers "github.com/google/flatbuffers/go"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// viewAct is what a person confirms with a secret that only opens private
// pages.
const viewAct = "view"

// Values as long as a page has to have room for. A longer one is refused when
// the page is written, and the person is sent to the app.
var longValues = map[confirm.Type]string{
	confirm.TypeAmount:   "9999999999.99 ETB",
	confirm.TypeAccount:  "1000 0000 0000 0000",
	confirm.TypeText:     "Twenty characters ok",
	confirm.TypeName:     "Twenty characters ok",
	confirm.TypeNumber:   "9999999999",
	confirm.TypePhone:    "+251911223344",
	confirm.TypeDate:     "2026-12-31",
	confirm.TypeInstant:  "2026-12-31T23:59:59.999Z",
	confirm.TypePercent:  "99.99",
	confirm.TypeSchedule: "monthly;999;2026-12-31",
}

// hasSecretPages says whether the app has words for a secret that its
// institution's own gateway takes (ADR-0146). The list of the words that name
// a secret is what turns the feature on.
func (u *unit) hasSecretPages() bool {
	secrets, _, _ := confirm.WordListKeys()
	return u.translationKeyID(secrets) != ""
}

// textKeys writes the names of the translation keys; 0 for an app without
// pages of a secret.
func (u *unit) textKeys(b *flatbuffers.Builder) flatbuffers.UOffsetT {
	if !u.hasSecretPages() {
		return 0
	}
	keys := slices.Clone(u.project.TranslationKeys.Doc.Keys)
	slices.SortFunc(keys, func(a, c schema.TranslationKey) int { return strings.Compare(a.Key, c.Key) })
	offs := make([]flatbuffers.UOffsetT, 0, len(keys))
	for i := range keys {
		name := b.CreateString(keys[i].Key)
		fbs.TextKeyStart(b)
		fbs.TextKeyAddName(b, name)
		fbs.TextKeyAddKey(b, createUUID(b, keys[i].ID))
		offs = append(offs, fbs.TextKeyEnd(b))
	}
	return offsetVector(b, offs)
}

// checkSecretPages checks the words of the pages that a gateway writes: they
// are there in every language, they read the same with and without
// MessageFormat, and what a data source of the channel confirms fits on two
// pages.
func (u *unit) checkSecretPages() {
	if !u.hasSecretPages() {
		return
	}
	u.useWordLists()
	for _, tag := range u.project.App.Doc.SupportedLocales {
		p := pageWriter{u: u, tag: tag}
		p.words()
		p.act("app.json", "/channels/ussd", confirm.Content{Act: viewAct})
		for _, pl := range u.plugins {
			if !pluginOnUSSD(pl) {
				continue
			}
			for i := range pl.doc.DataSources {
				p.source(pl, &pl.doc.DataSources[i], plxerr.Pointer("dataSources", strconv.Itoa(i)))
			}
		}
	}
}

// useWordLists marks the keys that no page or expression names as used.
func (u *unit) useWordLists() {
	for i := range u.project.TranslationKeys.Doc.Keys {
		if k := &u.project.TranslationKeys.Doc.Keys[i]; strings.HasPrefix(k.Key, "confirm-text.") {
			u.graph.add(Edge{From: u.project.App.Doc.ID, Kind: EdgeUsesTranslation, To: k.ID, File: "app.json", Path: "/channels/ussd"})
		}
	}
}

// pageWriter checks the pages of one language.
type pageWriter struct {
	u   *unit
	tag string
}

func (p pageWriter) wrong(file, ptr, format string, args ...any) {
	p.u.report(plxerr.ConfirmationInvalid, file, ptr, format+" in %s", append(args, p.tag)...)
}

// words checks the list of the words for a secret, without which the gateway
// could not know a page that asks for one.
func (p pageWriter) words() {
	secrets, asks, negations := confirm.WordListKeys()
	for _, key := range []string{secrets, asks, negations} {
		id := p.u.translationKeyID(key)
		if id == "" {
			continue // Only the first must be there, and it is.
		}
		text, problem := p.u.confirmationText(p.u.project.App.Doc, p.tag, id)
		if problem == "" && len(confirm.WordList(text)) == 0 {
			problem = "names no word"
		}
		if problem != "" {
			p.wrong("app.json", "/channels/ussd", "the translation %q %s", key, problem)
		}
	}
}

func (p pageWriter) source(pl *plugin, s *schema.DataSource, ptr string) {
	if s.Confirmation == nil {
		return
	}
	for i, a := range s.Confirmation.Acts {
		c := confirm.Content{Act: a.Act}
		for _, r := range a.Rows {
			row := confirm.Row{Key: r.Key, Type: confirm.Type(r.Type), Value: longValues[confirm.Type(r.Type)]}
			if row.Type == confirm.TypeCode {
				row.Value = p.longest(r)
			}
			c.Rows = append(c.Rows, row)
		}
		p.act(pl.file, ptr+"/confirmation"+plxerr.Pointer("acts", strconv.Itoa(i)), c)
	}
}

// longest is the code whose word takes the most room.
func (p pageWriter) longest(r schema.ConfirmationRow) string {
	var out string
	most := -1
	for _, code := range r.Codes {
		if text, _ := p.text(confirm.WordKey(r.Key, code)); len(text) > most {
			out, most = code, len(text)
		}
	}
	return out
}

// text is a word as it is written in the translations. The gateway knows no
// MessageFormat, so it must read the same with it.
func (p pageWriter) text(key string) (text, problem string) {
	id := p.u.translationKeyID(key)
	if id == "" {
		return "", "has no key"
	}
	raw, problem := p.u.approvedText(p.tag, id)
	switch {
	case problem != "":
		return "", problem
	case strings.ContainsAny(strings.ReplaceAll(raw, confirm.PageValue, ""), "{}'#<>"):
		return "", "holds a character that MessageFormat reads in another way"
	}
	return raw, ""
}

// act writes the pages of a content as the gateway will.
func (p pageWriter) act(file, ptr string, c confirm.Content) {
	pack := confirm.Pack{Texts: map[string]map[string]confirm.PackText{}}
	need := func(key string, must bool) {
		text, problem := p.text(key)
		switch {
		case problem == "":
			pack.Texts[key] = map[string]confirm.PackText{p.tag: {Text: text}}
		case must || p.u.translationKeyID(key) != "":
			p.wrong(file, ptr, "the page that asks for the secret needs the translation %q, which %s", key, problem)
		}
	}
	need(confirm.PageTitleKey(c.Act), false)
	need(confirm.PageAskKey(c.Act), true)
	need(confirm.PageMoreKey(), true)
	for _, r := range c.Rows {
		need(confirm.PageRowKey(r.Key), true)
		if code := r.Code(); code != "" {
			need(confirm.WordKey(r.Key, code), true)
		}
	}
	words, err := pack.Page(c, p.tag)
	if err != nil {
		return // Reported above.
	}
	if _, err := confirm.Pages(c, words); err != nil {
		p.wrong(file, ptr, "the act %q cannot be shown with values of a usual length: %s,", c.Act, strings.TrimPrefix(err.Error(), confirm.ErrForm.Error()+": "))
	}
}
