// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// noticeKind is an occasion on which the channel speaks for itself. The
// engine has texts of its own for the sessions it knows.
type noticeKind uint8

const (
	// noticeUnknownCode is for a code that is not in service.
	noticeUnknownCode noticeKind = iota
	// noticeProven ends the dial that proved a short code.
	noticeProven
	// noticePaused is for an app that is switched off on the channel and has
	// no message of its own.
	noticePaused
	// noticeChoose is for an answer to a shared menu that chooses nothing.
	noticeChoose
	// noticeBusy turns a new session away because there are too many.
	noticeBusy
	// noticeTooOften is for a person who began too many sessions.
	noticeTooOften
	// noticeNoPIN ends a session the person did not dial before it asks for
	// their PIN.
	noticeNoPIN
)

// defaultLanguage is the language of a text nobody chose one for.
const defaultLanguage = "en"

// notice returns a text in the language of a BCP 47 tag, in English for one
// it does not have. Each fits the smallest screen in its language.
func notice(kind noticeKind, locale string) string {
	language, _, _ := strings.Cut(locale, "-")
	amharic := strings.EqualFold(language, "am")
	switch kind {
	case noticeProven:
		if amharic {
			return "አጭር ቁጥሩ ተረጋግጧል። ስልኩን መዝጋት ይችላሉ።"
		}
		return "The short code is confirmed. You can close this screen."
	case noticePaused:
		if amharic {
			return "አገልግሎቱ ለጊዜው ተቋርጧል። እባክዎ ቆይተው ይሞክሩ።"
		}
		return "This service is paused. Please try again later."
	case noticeChoose:
		if amharic {
			return "ከአማራጮቹ አንዱን ይምረጡ።"
		}
		return "Choose one of the options."
	case noticeBusy:
		if amharic {
			return "አገልግሎቱ ተጨናንቋል። እባክዎ ከጥቂት ጊዜ በኋላ ይሞክሩ።"
		}
		return "The service is busy. Please try again in a moment."
	case noticeTooOften:
		if amharic {
			return "አገልግሎቱን ብዙ ጊዜ ደውለዋል። እባክዎ ቆይተው ይሞክሩ።"
		}
		return "You have dialled this service too often. Please try again later."
	case noticeNoPIN:
		if amharic {
			return "ለደህንነትዎ እዚህ ፒን አንጠይቅም። ለመቀጠል አጭር ቁጥሩን ይደውሉ።"
		}
		return "For your safety we do not ask for your PIN here. Dial the service to continue."
	case noticeUnknownCode:
	}
	if amharic {
		return "ይህ አጭር ቁጥር አገልግሎት ላይ አይደለም።"
	}
	return "This short code is not in service."
}

// localised returns the text for a language tag: that of the longest matching
// tag, else the English one, else the first by its tag, and the tag it is in.
func localised(texts map[string]string, locale string) (text, tag string) {
	for tag := locale; tag != ""; tag = tag[:max(0, strings.LastIndexByte(tag, '-'))] {
		if text := texts[tag]; text != "" {
			return text, tag
		}
	}
	for _, tag := range append([]string{defaultLanguage}, slices.Sorted(maps.Keys(texts))...) {
		if text := texts[tag]; text != "" {
			return text, tag
		}
	}
	return "", ""
}

// ellipsis ends a text that was cut; GSM-7 has no character for it.
const ellipsis = "..."

// refuse is the last screen of a session that does not go on. It is one
// screen, because nobody keeps the rest of it: a text that is too long for
// it, such as an app's own message on a small handset, loses its last words.
func (v *visit) refuse(text, locale string) textchan.Text {
	words := strings.Fields(text)
	for n := len(words); n > 0; n-- {
		body := strings.Join(words[:n], " ")
		if n < len(words) {
			body += ellipsis
		}
		t, err := v.handler.channel.Render(screen.Screen{Body: []screen.Block{{Kind: screen.BlockText, Text: body}}, Locale: locale, End: true}, 0, v.budget)
		if err == nil && !t.More {
			return t
		}
	}
	return textchan.Text{Body: textchan.Notice(textchan.NoticeUnavailable, ""), Encoding: encodingGSM7, End: true}
}
