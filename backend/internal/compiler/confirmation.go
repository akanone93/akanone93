// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"slices"
	"strconv"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/l10n"
	"github.com/nightCode42/plux3/backend/internal/l10n/mf"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// confirmationFeature is required by a bundle that declares a confirmation: an
// older runtime would send the operation without asking the person.
const confirmationFeature = "data.confirmation"

// confirmationRuntimes lists the runtime each revision of confirmationFeature
// first shipped in.
var confirmationRuntimes = []string{"0.6.0"}

// GatewayConfirmation is a source's general confirmation: where the content is
// in the request, and who makes the challenge and checks the signature
// (SEC-028, ADR-0145).
type GatewayConfirmation struct {
	Content, Evidence string
	// ByApplication says that the application checks the signature.
	ByApplication bool
	// OwnChallenge says that the phone computes the challenge, so that the
	// server takes no part.
	OwnChallenge bool
}

func gatewayConfirmation(c *schema.DataSourceConfirmation) *GatewayConfirmation {
	if c == nil {
		return nil
	}
	return &GatewayConfirmation{
		Content: c.Content, Evidence: c.Evidence,
		ByApplication: c.Verify == schema.ConfirmationPartyApplication,
		OwnChallenge:  c.Challenge == schema.ConfirmationPartyApplication,
	}
}

// checkConfirmation checks a source's general confirmation: that somebody can
// check the signature, and that every word a content can need is there in every
// language, so that no person is asked to confirm what the sheet cannot say
// (PLX-1616).
func (u *unit) checkConfirmation(pl *plugin, s *schema.DataSource, file, ptr string) {
	c := s.Confirmation
	if c == nil {
		return
	}
	u.useRevision(confirmationFeature, confirmationRuntimes, 1, vctx{file: file, ptr: ptr + "/confirmation", pl: pl})
	ptr += "/confirmation"
	wrong := func(at, format string, args ...any) {
		u.report(plxerr.ConfirmationInvalid, file, ptr+at, format, args...)
	}
	if s.Kind != schema.DataSourceKindRest && s.Kind != schema.DataSourceKindGraphql {
		wrong("", "data source %q sends no operations that a person could confirm", s.Name)
	}
	if s.Transaction != nil {
		wrong("", "data source %q declares a transaction and a confirmation; an operation is confirmed in one form", s.Name)
	}
	g := gatewayConfirmation(c)
	switch {
	case g.OwnChallenge && !g.ByApplication:
		wrong("/verify", "the server checks only challenges it has made: with challenge application, verify is application too")
	case g.ByApplication && c.Evidence == "":
		wrong("", "verify is application, so evidence names where the application finds it")
	case !g.ByApplication && c.Evidence != "":
		wrong("/evidence", "the server checks this confirmation, so no evidence is sent to the application")
	}
	if !g.OwnChallenge && s.Route == schema.DataSourceRouteDirect {
		u.report(plxerr.TransactionRequiresGateway, file, ptr[:len(ptr)-len("/confirmation")]+"/route",
			"data source %q takes the server's challenges and so cannot be direct: only the gateway checks them", s.Name)
	}
	acts := map[string]bool{}
	for i := range c.Acts {
		a := &c.Acts[i]
		at := plxerr.Pointer("acts", strconv.Itoa(i))
		if acts[a.Act] {
			wrong(at+"/act", "the act %q is declared twice", a.Act)
		}
		acts[a.Act] = true
		u.checkConfirmationAct(s, a, file, ptr+at)
	}
}

// checkConfirmationAct checks the rows of one act and all its words.
func (u *unit) checkConfirmationAct(s *schema.DataSource, a *schema.ConfirmationAct, file, ptr string) {
	u.confirmationWord(s, file, ptr+"/act", confirm.TitleKey(a.Act))
	keys := map[string]bool{}
	for i, r := range a.Rows {
		at := ptr + plxerr.Pointer("rows", strconv.Itoa(i))
		if keys[r.Key] {
			u.report(plxerr.ConfirmationInvalid, file, at+"/key", "the row %q is declared twice", r.Key)
		}
		keys[r.Key] = true
		u.confirmationWord(s, file, at+"/key", confirm.LabelKey(r.Key))
		if problem := codesProblem(r); problem != "" {
			u.report(plxerr.ConfirmationInvalid, file, at+"/codes", "the row %q %s", r.Key, problem)
			continue
		}
		for _, code := range rowCodes(r) {
			u.confirmationWord(s, file, at+"/codes", confirm.WordKey(r.Key, code))
		}
	}
}

// codesProblem says what is wrong with the codes of a row, or nothing.
func codesProblem(r schema.ConfirmationRow) string {
	switch r.Type {
	case schema.ConfirmationRowTypeCode:
		if len(r.Codes) == 0 {
			return "is a code and so names the codes it may have"
		}
	case schema.ConfirmationRowTypeSchedule:
		if i := slices.IndexFunc(r.Codes, func(c string) bool { return !slices.Contains(confirm.Rhythms, c) }); i >= 0 {
			return "names " + strconv.Quote(r.Codes[i]) + ", which is no rhythm"
		}
	default:
		if len(r.Codes) > 0 {
			return "has codes, which only a code or a schedule has"
		}
	}
	return ""
}

// rowCodes are the codes of a row that need a word.
func rowCodes(r schema.ConfirmationRow) []string {
	if r.Type == schema.ConfirmationRowTypeSchedule && len(r.Codes) == 0 {
		return confirm.Rhythms
	}
	return r.Codes
}

// confirmationWord requires the translation key named key, with one plain line
// in every language of the app that the release will hold.
func (u *unit) confirmationWord(s *schema.DataSource, file, ptr, key string) {
	id := u.translationKeyID(key)
	if id == "" {
		u.report(plxerr.ConfirmationInvalid, file, ptr, "the confirmation needs the translation key %q", key)
		return
	}
	u.graph.add(Edge{From: s.ID, Kind: EdgeUsesTranslation, To: id, File: file, Path: ptr})
	if len(u.tkeys[id].Args) > 0 {
		u.report(plxerr.ConfirmationInvalid, file, ptr, "the translation key %q takes arguments; a word beside a confirmed value holds no value itself", key)
		return
	}
	app := u.project.App.Doc
	for _, tag := range app.SupportedLocales {
		if _, problem := u.confirmationText(app, tag, id); problem != "" {
			u.report(plxerr.ConfirmationInvalid, file, ptr, "the translation %q %s in %s", key, problem, tag)
		}
	}
}

// confirmationText returns the text of a key as it stands on a confirmation in
// a language, or says why it cannot stand there.
func (u *unit) confirmationText(_ *schema.AppDocument, tag, id string) (shown, problem string) {
	text, problem := u.approvedText(tag, id)
	if problem != "" {
		return "", problem
	}
	m, err := mf.Parse(text)
	if err != nil {
		return "", "is no valid message"
	}
	loc, err := l10n.Load(tag)
	if err != nil {
		loc = nil
	}
	if shown, err = m.Format(loc, nil); err != nil || !confirm.IsWord(shown) {
		return "", "is not one plain line of at most 140 characters"
	}
	return shown, ""
}

// approvedText is a translation as it is written, if the release will hold it.
func (u *unit) approvedText(tag, id string) (text, problem string) {
	app := u.project.App.Doc
	i := slices.IndexFunc(u.project.Translations, func(t schema.Loaded[schema.TranslationsDocument]) bool {
		return t.Doc != nil && t.Doc.Locale == tag
	})
	if i < 0 {
		return "", "is missing"
	}
	doc := u.project.Translations[i].Doc
	text, ok := doc.Messages[id]
	if !ok {
		return "", "is missing"
	}
	if requireApproved(app) && tag != app.DefaultLocale && doc.States[id] != schema.TranslationStateApproved {
		return "", "is not approved and so left out of the release"
	}
	return text, ""
}

// translationKeyID finds a translation key by its name; "" without one.
func (u *unit) translationKeyID(name string) string {
	tk := u.project.TranslationKeys
	if tk == nil || tk.Doc == nil {
		return ""
	}
	for i := range tk.Doc.Keys {
		if tk.Doc.Keys[i].Key == name {
			return tk.Doc.Keys[i].ID
		}
	}
	return ""
}

// confirmationConfig is what the runtime reads: the declaration with its words
// in every language. All other translations are in the app's bundle; these are
// here, so that the digest of this bundle, which the person's signature covers,
// is the digest of the words they have read.
func (u *unit) confirmationConfig(c *schema.DataSourceConfirmation) map[string]any {
	acts := map[string]any{}
	for _, a := range c.Acts {
		rows := map[string]any{}
		for _, r := range a.Rows {
			row := map[string]any{"type": string(r.Type), "label": u.confirmationWords(confirm.LabelKey(r.Key))}
			if codes := rowCodes(r); len(codes) > 0 {
				words := map[string]any{}
				for _, code := range codes {
					words[code] = u.confirmationWords(confirm.WordKey(r.Key, code))
				}
				row["codes"] = words
			}
			rows[r.Key] = row
		}
		acts[a.Act] = map[string]any{"title": u.confirmationWords(confirm.TitleKey(a.Act)), "rows": rows}
	}
	out := map[string]any{"content": c.Content, "acts": acts}
	for member, v := range map[string]string{
		"evidence": c.Evidence, "challenge": string(c.Challenge), "verify": string(c.Verify), "obscured": string(c.Obscured),
	} {
		if v != "" {
			out[member] = v
		}
	}
	return out
}

// confirmationWords returns the text of a key in every language of the app.
func (u *unit) confirmationWords(key string) map[string]any {
	app, id := u.project.App.Doc, u.translationKeyID(key)
	out := map[string]any{}
	for _, tag := range app.SupportedLocales {
		if text, problem := u.confirmationText(app, tag, id); problem == "" {
			out[tag] = text
		}
	}
	return out
}
