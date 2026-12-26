// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"
	"testing"

	flatbuffers "github.com/google/flatbuffers/go"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
)

// Verifies: CHN-026.
func TestLanguageIsNegotiated_CHN_026(t *testing.T) {
	t.Parallel()
	r := openState(t)
	if got := r.Languages(); !slices.Equal(got, []string{"am-ET", "en"}) {
		t.Errorf("languages %v", got)
	}
	for wish, want := range map[string]string{
		"": "en", "am": "am-ET", "am-ET": "am-ET", "AM_et": "am-ET", "en-GB": "en", "fr": "en", "not a tag": "en",
	} {
		l := r.negotiate(wish)
		if l.tag != want || l.chain[len(l.chain)-1] != "en" {
			t.Errorf("%q gives %+v, want %s", wish, l, want)
		}
	}
	if got := r.negotiate("am").chain; !slices.Equal(got, []string{"am-ET", "am", "en"}) {
		t.Errorf("chain %v", got)
	}
}

// Messages, plurals, numbers and dates come out in the person's language.
// Verifies: CHN-026.
func TestMessagesAreFormatted_CHN_026(t *testing.T) {
	t.Parallel()
	r := openState(t)
	for locale, want := range map[string][]string{
		"en":    {"1 note", "3 notes", "On March 14, 2026", "1,234.5"},
		"am-ET": {"1 ማስታወሻ", "3 ማስታወሻዎች", "ቀን 14 ማርች 2026", "1,234.5"},
	} {
		s := startSession(t, r, sessionOptions{locale: locale})
		in := openDetail(t, s, nil)
		e := in.state.view()
		text := func(child int) pxl.Value {
			v, err := eval(in.model.nodes[in.model.nodes[0].children[child]].props[0].value, e)
			if err != nil {
				t.Error(err)
			}
			return v
		}
		one := text(0)
		if err := e.write("page.n", int64(3), false); err != nil {
			t.Fatal(err)
		}
		if got := []string{one.(string), text(0).(string), text(1).(string), text(3).(string)}; !slices.Equal(got, want) {
			t.Errorf("%s: %q, want %q", locale, got, want)
		}
		title, err := eval(in.model.title, e)
		if err != nil || title != "Only in English" {
			t.Errorf("title %v, %v", title, err)
		}
		if _, err := eval(in.model.title, e); err != nil {
			t.Error(err)
		}
		problems := s.takeProblems()
		if locale == "en" {
			if len(problems) != 0 {
				t.Errorf("problems %v", problems)
			}
			continue
		}
		if len(problems) != 1 {
			t.Fatalf("a missing message is reported %d times", len(problems))
		}
		wantCode(t, problems[0], plxerr.TranslationFallback)
	}
}

// The l10n functions of PXL see the messages of the bundle that asks.
// Verifies: CHN-026.
func TestPXLSeesTheLanguage_CHN_026(t *testing.T) {
	t.Parallel()
	r := openState(t)
	s := startSession(t, r, sessionOptions{locale: "am"})
	c := s.localeContext(&r.plugins[0].ownerModel)
	if c == nil || c != s.localeContext(&r.plugins[0].ownerModel) {
		t.Fatal("the context is not kept")
	}
	if got, ok := c.Translate(countKey, map[string]string{"count": "1"}); !ok || got != "1 ማስታወሻ" {
		t.Errorf("t() gives %q, %t", got, ok)
	}
	if _, ok := c.Translate("01F0C450-0000-7000-8000-000000000999", nil); ok {
		t.Error("t() finds a key that is not there")
	}
	if got, ok := s.translate(&r.app.ownerModel, onlyKey, nil); ok != (r.app.message("en", onlyKey) != nil) {
		t.Errorf("the app's own message is %q", got)
	}
}

func TestMessageArguments(t *testing.T) {
	t.Parallel()
	if messageArg(decimal.New(150, 2)) == nil || messageArg(pxl.List{}) != nil || messageArg(nil) != nil {
		t.Error("a decimal is an argument, a list and null are none")
	}
	at := messageArg(pxl.DateTime{Millis: 0, Offset: 90})
	if at != messageArg(pxl.DateTime{Millis: 90 * 60 * 1000}) || at == messageArg(pxl.Date(0)) {
		t.Errorf("a date-time is not shown at its own offset: %v", at)
	}
}

// A bundle from before the message tree, or with a damaged one, is read from
// its text, and an app without locale data still shows its messages.
func TestMessagesWithoutTreeOrData(t *testing.T) {
	t.Parallel()
	r := openState(t)
	app := *r.app
	app.catalogues = map[string]*catalogue{"en": {section: localeSection(t, map[uint64][2]string{
		1: {"{count, plural, one {one} other {#}}", ""}, 2: {"{count, broken", ""}, 3: {"text", "\xff\xff"}, 4: {"{count, plural, other {#}}", ""},
	})}}
	plain := *r
	plain.app = &app
	s := startSession(t, &plain, sessionOptions{})
	if s.localeContext(&app.ownerModel) != nil {
		t.Error("PXL has a locale without data")
	}
	for id, want := range map[string]string{
		"00000000-0000-0000-0000-000000000001": "2,000", "00000000-0000-0000-0000-000000000002": "{count, broken", "00000000-0000-0000-0000-000000000003": "text",
	} {
		if got, ok := s.translate(&app.ownerModel, id, map[string]pxl.Value{"count": int64(2000)}); !ok || got != want {
			t.Errorf("%s is %q, want %q", id, got, want)
		}
	}
	s.takeProblems()
	s.translate(&app.ownerModel, "00000000-0000-0000-0000-000000000004", map[string]pxl.Value{"count": "no number"})
	problems := s.takeProblems()
	if len(problems) != 1 {
		t.Fatalf("problems %v", problems)
	}
	wantCode(t, problems[0], plxerr.MessageFormatFailed)
}

func localeSection(t testing.TB, messages map[uint64][2]string) []byte {
	t.Helper()
	b := flatbuffers.NewBuilder(0)
	var offs []flatbuffers.UOffsetT
	for id, m := range messages {
		text, ast := b.CreateString(m[0]), b.CreateByteVector([]byte(m[1]))
		fbs.MessageStart(b)
		fbs.MessageAddKey(b, fbs.CreateUuid(b, 0, id))
		fbs.MessageAddText(b, text)
		fbs.MessageAddAst(b, ast)
		offs = append(offs, fbs.MessageEnd(b))
	}
	fbs.LocaleStartMessagesVector(b, len(offs))
	for _, o := range offs {
		b.PrependUOffsetT(o)
	}
	list := b.EndVector(len(offs))
	fbs.LocaleStart(b)
	fbs.LocaleAddMessages(b, list)
	b.Finish(fbs.LocaleEnd(b))
	return b.FinishedBytes()
}
