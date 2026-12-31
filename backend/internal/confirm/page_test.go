// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package confirm

import (
	"bytes"
	"encoding/json"
	"os"
	"slices"
	"strings"
	"testing"
)

const pageVectors = "../../../schema/testdata/confirmation/pages.json"

type pageFile struct {
	Comment string       `json:"comment"`
	Pack    string       `json:"pack"`
	Pages   []pageVector `json:"pages"`
	Asks    []asksVector `json:"asks"`
}

type pageVector struct {
	Name     string   `json:"name"`
	Content  string   `json:"content"`
	Language string   `json:"language"`
	Pages    []string `json:"pages,omitempty"`
	Lines    string   `json:"lines,omitempty"`
	OK       bool     `json:"ok"`
}

type asksVector struct {
	Page string `json:"page"`
	Asks bool   `json:"asks"`
}

func said(s string) PackText { return PackText{Text: s} }

func samplePack() Pack {
	en := func(s string) map[string]PackText { return map[string]PackText{"en": said(s)} }
	both := func(en, am string) map[string]PackText { return map[string]PackText{"en": said(en), "am": said(am)} }
	return Pack{
		Release: "sha256:" + strings.Repeat("ab", 32), Languages: []string{"en", "am"},
		Texts: map[string]map[string]PackText{
			"confirm-text.act.archive-delete": both("Delete archive", "ማህደር ሰርዝ"),
			"confirm-text.ask.archive-delete": both("Enter code. 0 Back", "ኮድ ያስገቡ። 0 ተመለስ"),
			"confirm-text.ask.view":           en("Enter code to see this page"),
			"confirm-text.row.name":           both("{v}.", "{v}።"),
			"confirm-text.row.files":          both("{v} files.", "{v} ፋይሎች።"),
			"confirm-text.row.kept-until":     both("Kept until {v}.", "እስከ {v}።"),
			"confirm-text.row.account":        en("From {v}."),
			"confirm-text.row.state":          en("It is {v}."),
			"confirm.state.half-empty":        en("half empty"),
			"confirm-text.row.repeat":         en("Repeats {v}."),
			"confirm.repeat.weekly":           en("every week"),
			"confirm-text.row.broken":         en("{v} and {v}."),
			"confirm-text.more":               both("1 Next", "1 ቀጣይ"),
			"menu.title":                      both("Archives", "ማህደሮች"),
		},
		Words: map[string]PackWords{
			"en": {Secrets: []string{"code", "pin"}, Asks: []string{"enter"}, Negations: []string{"never"}},
			"am": {Secrets: []string{"ኮድ"}, Asks: []string{}, Negations: []string{}},
		},
	}
}

func contentOf(act string, rows ...Row) Content {
	return Content{Act: act, Rows: rows, Ref: "arc_1", Until: "2026-12-31T12:00:00.000Z"}
}

func pageCases() (out []pageVector) {
	name := func(n int) Row { return Row{Key: "name", Type: TypeText, Value: strings.Repeat("a", n)} }
	files := Row{Key: "files", Type: TypeNumber, Value: "1284"}
	until := Row{Key: "kept_until", Type: "date", Value: "2027-01-31"}
	for _, c := range []struct {
		name, language string
		content        Content
	}{
		{"one page", "en", contentOf("archive_delete", Row{Key: "name", Type: TypeText, Value: "Reports 2024"}, files, until)},
		{"another script has 70 characters and needs two pages", "am", contentOf("archive_delete", Row{Key: "name", Type: TypeText, Value: "Reports 2024 of the office"}, files, until)},
		{"no rows and no title", "en", contentOf("view")},
		{"a masked account", "en", contentOf("archive_delete", Row{Key: "account", Type: "account", Value: "•••• 1234"})},
		{"a code and a rhythm", "en", contentOf("archive_delete", Row{Key: "state", Type: TypeCode, Value: "half_empty"}, Row{Key: "repeat", Type: "schedule", Value: "weekly;4;-"})},
		{"one letter outside GSM-7 changes the limit", "en", contentOf("archive_delete", Row{Key: "name", Type: TypeText, Value: "Berichte ł"}, files, until)},
		{"exactly 182 characters", "en", contentOf("archive_delete", name(112), files, until)},
		{"one more is divided before the last row", "en", contentOf("archive_delete", name(113), files, until)},
		{"braces count two", "en", contentOf("archive_delete", Row{Key: "name", Type: TypeText, Value: strings.Repeat("a", 109) + "[]"}, files, until)},
		{"a value that looks like a place", "en", contentOf("archive_delete", Row{Key: "name", Type: TypeText, Value: "{v} {v}"}, files)},
		{"a row that fits nowhere", "en", contentOf("archive_delete", name(140), Row{Key: "account", Type: TypeName, Value: strings.Repeat("b", 180)})},
		{"a language that the pack lacks", "de", contentOf("view")},
		{"an act without a request", "en", contentOf("archive_keep")},
		{"a row that holds its value twice", "en", contentOf("archive_delete", Row{Key: "broken", Type: TypeText, Value: "a"})},
		{"a code without a word", "en", contentOf("archive_delete", Row{Key: "state", Type: TypeCode, Value: "full"})},
	} {
		raw, err := c.content.Canonical(Limits{Rows: 12, Bytes: 8192})
		if err != nil {
			panic(c.name + ": " + err.Error())
		}
		v := pageVector{Name: c.name, Content: string(raw), Language: c.language}
		if pages, err := pagesOf(samplePack(), c.content, c.language); err == nil {
			v.Pages, v.Lines, v.OK = pages, Hash(PageLines(pages)), true
		}
		out = append(out, v)
	}
	return out
}

func pagesOf(p Pack, c Content, language string) ([]string, error) {
	w, err := p.Page(c, language)
	if err != nil {
		return nil, err
	}
	return Pages(c, w)
}

func asksCases() (out []asksVector) {
	for _, page := range []string{
		"Archives\n1 Reports\n2 Letters", "Balance 1,284.00\n0 Back", "Topping up\n1 Next",
		"Enter your PIN", "Your p.i.n", "P I N please", "P1N?", "ΡΙΝ", "pіn", "Ｐｉｎ", "Pín", "PINcode", "mypin 1",
		"Decode 1", "ኮድዎን ያስገቡ", "P\u200bIN", "Archives \u202e", "Pi\u00adn",
	} {
		out = append(out, asksVector{Page: page, Asks: AsksSecret(page, samplePack().Secrets())})
	}
	return out
}

// Verifies: USSD-021, SEC-028.
// The vectors are what the gateway, the ussd role, the compiler and an
// application agree on, so each reads them.
func TestPageVectors_USSD_021(t *testing.T) {
	t.Parallel()
	pack, err := samplePack().Canonical()
	if err != nil {
		t.Fatal(err)
	}
	want := pageFile{
		Comment: "The pages of a secret on a channel of plain text (docs/reference/ussd-gateway.md). Written by backend/internal/confirm: go test ./internal/confirm -update.",
		Pack:    string(pack), Pages: pageCases(), Asks: asksCases(),
	}
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(want); err != nil {
		t.Fatal(err)
	}
	if *update {
		if err := os.WriteFile(pageVectors, buf.Bytes(), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	have, err := os.ReadFile(pageVectors)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(have, buf.Bytes()) {
		t.Error("the pages differ from the vectors; run with -update and review")
	}
}

// Verifies: USSD-021.
func TestPagesNeverLoseAFact_USSD_021(t *testing.T) {
	t.Parallel()
	for _, v := range pageCases() {
		if !v.OK {
			if len(v.Pages) != 0 {
				t.Errorf("%s: refused and written", v.Name)
			}
			continue
		}
		c, err := Parse([]byte(v.Content), Limits{Rows: 12, Bytes: 8192})
		if err != nil {
			t.Fatal(err)
		}
		all := strings.Join(v.Pages, "\n")
		for _, r := range c.Rows {
			if r.Code() == "" && !strings.Contains(all, strings.ReplaceAll(r.Value, "•", "*")) {
				t.Errorf("%s: the value of %s is missing or divided", v.Name, r.Key)
			}
		}
		for _, p := range v.Pages {
			if !setOf(all).fits(p) {
				t.Errorf("%s: a page is too long", v.Name)
			}
		}
	}
}

// Verifies: USSD-021.
func TestAsksSecret_USSD_021(t *testing.T) {
	t.Parallel()
	plain := []string{"Archives\n1 Reports\n2 Letters", "Balance 1,284.00\n0 Back", "Topping up\n1 Next"}
	for _, v := range asksCases() {
		if want := !slices.Contains(plain, v.Page); v.Asks != want {
			t.Errorf("AsksSecret(%q) = %v", v.Page, v.Asks)
		}
	}
	if !AsksSecret("Archives", nil) {
		t.Error("without words a page passes")
	}
}

func TestPackForm(t *testing.T) {
	t.Parallel()
	good, err := samplePack().Canonical()
	if err != nil {
		t.Fatal(err)
	}
	if p, err := ParsePack(good, len(good)); err != nil || len(p.Texts) != len(samplePack().Texts) {
		t.Fatalf("ParsePack: %v", err)
	}
	for name, bad := range map[string][]byte{
		"too large":        append([]byte(" "), good...),
		"another member":   bytes.Replace(good, []byte(`{"languages"`), []byte(`{"extra":1,"languages"`), 1),
		"a member twice":   bytes.Replace(good, []byte(`{"languages"`), []byte(`{"languages":["en"],"languages"`), 1),
		"an unnamed tag":   bytes.Replace(good, []byte(`["en","am"]`), []byte(`["en"]`), 1),
		"a tag twice":      bytes.Replace(good, []byte(`["en","am"]`), []byte(`["en","am","am"]`), 1),
		"no release":       bytes.Replace(good, []byte(`"release":"sha256:`), []byte(`"release":" sha256:`), 1),
		"something behind": append(bytes.Clone(good), '1'),
		"nothing":          nil,
	} {
		most := 1 << 20
		if name == "too large" {
			most = len(good)
		}
		if _, err := ParsePack(bad, most); err == nil {
			t.Errorf("%s: read", name)
		}
	}
	draft := samplePack()
	draft.Texts["confirm-text.ask.view"]["en"] = PackText{Text: "Enter code", Draft: true}
	if _, err := draft.Page(contentOf("view"), "en"); err == nil {
		t.Error("a draft is shown")
	}
	if !bytes.HasPrefix(SignedPack(good), []byte("plux/text-pack/v1\x00{")) {
		t.Error("the signature covers no name of its use")
	}
}

func FuzzAsksSecret(f *testing.F) {
	for _, v := range asksCases() {
		f.Add(v.Page)
	}
	secrets := samplePack().Secrets()
	f.Fuzz(func(t *testing.T, page string) {
		if !AsksSecret(page+" PIN", secrets) || !AsksSecret(page+"\nPIN", secrets) {
			t.Errorf("a request behind %q passes", page)
		}
	})
}
