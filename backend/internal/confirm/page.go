// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package confirm

import (
	"crypto/sha256"
	"strings"
	"unicode"
	"unicode/utf16"

	"golang.org/x/text/unicode/norm"
)

// PageWords are the words of one content in one language on a page of plain
// text.
type PageWords struct {
	// Title stands before the rows and may be empty.
	Title string
	// Ask asks for the secret and ends the page.
	Ask string
	// Rows holds a text with {v} once for the key of each row.
	Rows map[string]string
	// Codes holds the word of a code by WordKey.
	Codes map[string]string
	// More is the choice that leads to the second page.
	More string
}

// The longest page, in the units of its character set.
const (
	PageGSM7 = 182
	PageUCS2 = 70
)

// PageValue is the place of the value in the text of a row.
const PageValue = "{v}"

// Pages writes the pages on which a phone without an app shows a content and
// asks for a secret. The same content and words always give the same pages:
//
//   - the title, every row in its order and the request, joined by one space;
//   - one character outside GSM-7 anywhere sends every page in UCS-2;
//   - what is too long for one page is divided between two rows, as late as the
//     first page allows; the first page then ends with More;
//   - a row is never divided, and what needs a third page is refused.
//
// The values stand as they are signed; only the point of a masked account is
// written as a star, because GSM-7 has no point.
func Pages(c Content, w PageWords) ([]string, error) {
	parts := []string{w.Title}
	for _, r := range c.Rows {
		row, err := pageRow(r, w)
		if err != nil {
			return nil, err
		}
		parts = append(parts, row)
	}
	parts = append(parts, w.Ask)
	if w.Title != "" && !IsWord(w.Title) || !IsWord(w.Ask) || !IsWord(w.More) {
		return nil, refuse("a word of the page is missing or no plain line")
	}
	whole := joined(parts)
	set := setOf(whole + w.More)
	if set.fits(whole) {
		return []string{whole}, nil
	}
	// The title and the rows before taken stand first.
	for taken := len(c.Rows); taken > 1; taken-- {
		first := joined(append(append([]string{}, parts[:taken]...), w.More))
		if !set.fits(first) {
			continue
		}
		if second := joined(parts[taken:]); set.fits(second) {
			return []string{first, second}, nil
		}
		break
	}
	return nil, refuse("the content does not fit on two pages")
}

func pageRow(r Row, w PageWords) (string, error) {
	text, value := w.Rows[r.Key], strings.ReplaceAll(r.Value, "•", "*")
	if code := r.word(); code != "" {
		word := w.Codes[WordKey(r.Key, code)]
		if !IsWord(word) {
			return "", refuse("the word of a code is missing")
		}
		// The rest of a schedule, its count and its end, stays as it is signed.
		value = word + strings.TrimPrefix(r.Value, code)
	}
	if !IsPageRow(text) {
		return "", refuse("the text of a row is missing or does not hold its value once")
	}
	return strings.Replace(text, PageValue, value, 1), nil
}

// IsPageRow reports whether a translation can stand around a value: one plain
// line that holds {v} once and nothing else in braces.
func IsPageRow(s string) bool {
	return IsWord(s) && strings.Count(s, PageValue) == 1 && strings.Count(s, "{") == 1 && strings.Count(s, "}") == 1
}

func joined(parts []string) string {
	var out []string
	for _, p := range parts {
		if p != "" {
			out = append(out, p)
		}
	}
	return strings.Join(out, " ")
}

// PageLines returns the hash of the pages as they were sent, joined by a line
// feed: the lines of Shown on a channel of plain text.
func PageLines(pages []string) [sha256.Size]byte {
	return sha256.Sum256([]byte(strings.Join(pages, "\n")))
}

// charset is the alphabet that a network sends a page in.
type charset struct{ gsm bool }

// gsmBasic takes one unit a character and gsmExtended two (3GPP TS 23.038).
const (
	gsmBasic = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?" +
		"¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà"
	gsmExtended = "\f^{}\\[~]|€"
)

func setOf(s string) charset {
	for _, r := range s {
		if !strings.ContainsRune(gsmBasic, r) && !strings.ContainsRune(gsmExtended, r) {
			return charset{}
		}
	}
	return charset{gsm: true}
}

func (c charset) fits(s string) bool {
	units := 0
	for _, r := range s {
		switch {
		case !c.gsm:
			units += max(1, utf16.RuneLen(r))
		case strings.ContainsRune(gsmExtended, r):
			units += 2
		default:
			units++
		}
	}
	if c.gsm {
		return units <= PageGSM7
	}
	return units <= PageUCS2
}

// AsksSecret reports whether a page that was not written from a content names a
// secret, or could hide that it does. Without words nothing can be told, so
// every page does.
func AsksSecret(page string, secrets []string) bool {
	if len(secrets) == 0 {
		return true
	}
	for line := range strings.SplitSeq(page, "\n") {
		if hides(line) {
			return true
		}
	}
	text := folded(page)
	words := spelledOut(text)
	for _, s := range secrets {
		s = folded(s)
		if s == "" {
			continue
		}
		if !isASCII(s) || strings.ContainsFunc(s, unicode.IsSpace) {
			// Scripts without spaces between words, and names of two words.
			if strings.Contains(text, s) {
				return true
			}
			continue
		}
		for _, w := range words {
			if strings.HasPrefix(w, s) || strings.HasSuffix(w, s) {
				return true
			}
		}
	}
	return false
}

// hides reports a character that a reader does not see or that turns the text.
func hides(line string) bool {
	return !utf8Valid(line) || strings.ContainsFunc(line, func(r rune) bool {
		return hidden(r) || unicode.IsControl(r) || unicode.Is(unicode.Cf, r)
	})
}

func utf8Valid(s string) bool { return strings.ToValidUTF8(s, "") == s }

// folded brings letters that look alike to one form: the compatibility forms
// (full width, mathematical), without marks, in small letters.
func folded(s string) string {
	return strings.Map(func(r rune) rune {
		if unicode.Is(unicode.Mn, r) {
			return -1
		}
		if to, ok := lookalikes[unicode.ToLower(r)]; ok {
			return to
		}
		return unicode.ToLower(r)
	}, norm.NFKD.String(s))
}

// lookalikes are letters and digits that a person reads as a Latin letter.
var lookalikes = map[rune]rune{
	'а': 'a', 'α': 'a', 'с': 'c', 'ϲ': 'c', 'ԁ': 'd', 'е': 'e', 'ε': 'e', 'һ': 'h', 'і': 'i', 'ι': 'i', 'ı': 'i',
	'1': 'i', '!': 'i', '|': 'i', 'к': 'k', 'κ': 'k', 'м': 'm', 'μ': 'm', 'п': 'n', 'ո': 'n', 'ν': 'n', 'η': 'n',
	'о': 'o', 'ο': 'o', '0': 'o', 'р': 'p', 'ρ': 'p', 'ѕ': 's', '$': 's', '5': 's', 'т': 't', 'τ': 't',
	'υ': 'u', 'ԝ': 'w', 'ω': 'w', 'х': 'x', 'χ': 'x', 'у': 'y', '3': 'e', '4': 'a', '@': 'a',
}

// spelledOut divides a text into its words and reads letters that stand alone,
// such as "p i n" and "p.i.n", as one.
func spelledOut(text string) []string {
	var out []string
	var alone strings.Builder
	flush := func() {
		if alone.Len() > 0 {
			out = append(out, alone.String())
			alone.Reset()
		}
	}
	for _, w := range strings.FieldsFunc(text, func(r rune) bool { return !unicode.IsLetter(r) && !unicode.IsDigit(r) }) {
		if len([]rune(w)) == 1 {
			alone.WriteString(w)
			continue
		}
		flush()
		out = append(out, w)
	}
	flush()
	return out
}

func isASCII(s string) bool {
	for i := range len(s) {
		if s[i] >= 0x80 {
			return false
		}
	}
	return true
}

// IsGSM7 reports whether a network sends a text in GSM-7.
func IsGSM7(s string) bool { return setOf(s).gsm }
