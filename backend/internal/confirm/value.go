// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package confirm

import (
	"crypto/sha256"
	"encoding/base64"
	"regexp"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"

	"golang.org/x/text/unicode/norm"
)

// Type is the type of a row's value, by which the runtime formats it.
type Type string

// The types.
const (
	// TypeAmount is a decimal number with all its decimals, a space and the code of a currency.
	TypeAmount Type = "amount"
	// TypeAccount is a number or code that a person compares, in parts.
	TypeAccount Type = "account"
	// TypeText is another text that is compared as it is.
	TypeText Type = "text"
	// TypeName is the name of a person, a shop or a thing.
	TypeName Type = "name"
	// TypeNumber is a count.
	TypeNumber Type = "number"
	// TypePhone is a phone number in the form E.164.
	TypePhone Type = "phone"
	// TypeDate is a day of the Gregorian calendar.
	TypeDate Type = "date"
	// TypeInstant is a moment in UTC with milliseconds.
	TypeInstant Type = "instant"
	// TypePercent is a decimal number in percent.
	TypePercent Type = "percent"
	// TypeSchedule is a rhythm, the number of times and the last day.
	TypeSchedule Type = "schedule"
	// TypeCode is a code that a translation says in words.
	TypeCode Type = "code"
)

// Types are all types, in the order of the documentation.
var Types = []Type{
	TypeAmount, TypeAccount, TypeText, TypeName, TypeNumber, TypePhone, TypeDate, TypeInstant, TypePercent, TypeSchedule, TypeCode,
}

// Rhythms are the first parts of a schedule. A row of this type needs the word
// of each in the translations.
var Rhythms = []string{"once", "daily", "weekly", "biweekly", "monthly", "yearly", "any"}

const (
	dayForm     = "2006-01-02"
	instantForm = "2006-01-02T15:04:05.000Z"
	// Characters of the longest name and the longest other text.
	nameLength, textLength = 200, 140
)

var (
	codeForm     = regexp.MustCompile(`^[a-z0-9]+(_[a-z0-9]+)*$`)
	refForm      = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$`)
	languageForm = regexp.MustCompile(`^[a-z]{2,8}(-[A-Za-z0-9]{1,8})*$`)
	amountForm   = regexp.MustCompile(`^(0|[1-9][0-9]{0,18})(\.[0-9]{1,8})? [A-Z][A-Z0-9]{2,7}$`)
	accountForm  = regexp.MustCompile(`^[A-Z0-9•]{1,64}( [A-Z0-9•]{1,64}){0,3}$`)
	numberForm   = regexp.MustCompile(`^(0|[1-9][0-9]{0,18})$`)
	phoneForm    = regexp.MustCompile(`^\+[1-9][0-9]{6,14}$`)
	percentForm  = regexp.MustCompile(`^(0|[1-9][0-9]{0,8})(\.[0-9]{0,3}[1-9])?$`)
	scheduleForm = regexp.MustCompile(`^(once|daily|weekly|biweekly|monthly|yearly|any);(-|[1-9][0-9]{0,8});(-|[0-9]{4}-[0-9]{2}-[0-9]{2})$`)
)

// Accepts reports whether a text is the one form of a value of this type.
func (t Type) Accepts(v string) bool {
	switch t {
	case TypeAmount:
		return amountForm.MatchString(v)
	case TypeAccount:
		return accountForm.MatchString(v)
	case TypeText:
		return isPlain(v, textLength)
	case TypeName:
		return isPlain(v, nameLength)
	case TypeNumber:
		return numberForm.MatchString(v)
	case TypePhone:
		return phoneForm.MatchString(v)
	case TypeDate:
		return isDay(v)
	case TypeInstant:
		return isInstant(v)
	case TypePercent:
		return percentForm.MatchString(v)
	case TypeSchedule:
		return isSchedule(v)
	case TypeCode:
		return isCode(v)
	default:
		return false
	}
}

func isCode(s string) bool     { return len(s) <= 40 && codeForm.MatchString(s) }
func isName(s string) bool     { return refForm.MatchString(s) }
func isLanguage(s string) bool { return len(s) <= 35 && languageForm.MatchString(s) }

// isHash reports whether s is a SHA-256 in base64url without padding. The last
// letter carries two bits that belong to nothing; they are zero in the one form.
func isHash(s string) bool {
	b, err := base64.RawURLEncoding.Strict().DecodeString(s)
	return err == nil && len(b) == sha256.Size && !strings.ContainsAny(s, "\r\n")
}

func isDay(s string) bool {
	t, err := time.Parse(dayForm, s)
	return err == nil && t.Year() >= 1 && t.Format(dayForm) == s
}

func isInstant(s string) bool {
	t, err := time.Parse(instantForm, s)
	return err == nil && t.Year() >= 1 && t.Format(instantForm) == s
}

func isSchedule(s string) bool {
	m := scheduleForm.FindStringSubmatch(s)
	return m != nil && (m[1] != "once" || m[2] == "-") && (m[3] == "-" || isDay(m[3]))
}

// isPlain reports whether a person can compare a text of at most most
// characters: one line in the form NFC that begins with a letter and not with a
// mark, without spaces at its ends or twice, and without characters that cannot
// be seen, that change the direction of writing, or that hide others.
func isPlain(s string, most int) bool {
	if s == "" || !utf8.ValidString(s) || utf8.RuneCountInString(s) > most || !norm.NFC.IsNormalString(s) ||
		strings.TrimSpace(s) != s || strings.Contains(s, "  ") {
		return false
	}
	for i, r := range s {
		if i == 0 && unicode.IsMark(r) {
			return false
		}
		if r != ' ' && !unicode.IsGraphic(r) || r != ' ' && unicode.IsSpace(r) || hidden(r) {
			return false
		}
	}
	return true
}

// hidden reports the characters that Unicode counts as visible although a
// person does not see them.
func hidden(r rune) bool {
	return unicode.In(r, unicode.Other_Default_Ignorable_Code_Point, unicode.Variation_Selector) || r == '\u2800'
}

// wordLength is the number of characters of the longest title, label or word.
const wordLength = 140

// IsWord reports whether a translation can stand on a confirmation: one plain
// line, so that it can neither hide a value nor look like a second row.
func IsWord(s string) bool { return isPlain(s, wordLength) }
