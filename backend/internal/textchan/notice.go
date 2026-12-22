// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan

import "strings"

// NoticeKind is an occasion on which the engine speaks for itself.
type NoticeKind uint8

// The kinds of notices.
const (
	// NoticeUnavailable is for a session whose state or release cannot be
	// reached.
	NoticeUnavailable NoticeKind = iota + 1
	// NoticeExpired is for a reply to a session that is over.
	NoticeExpired
	// NoticeReplaced is for a reply to a session that a newer one ended.
	NoticeReplaced
	// NoticeError is for a step that failed. The person may have paid by
	// then, so it asks to check before trying again.
	NoticeError
	// NoticeMessageFollows is for a step that goes on without the person.
	NoticeMessageFollows
	// NoticeInvalid stands above a screen whose reply was not understood.
	NoticeInvalid
)

// Notice returns the engine's own text in the language of a BCP 47 tag, and
// in English for a language it does not have. The app cannot be asked for
// these texts: they are shown when it cannot run. Each fits the smallest
// screen of USSD in its language, 80 characters in Amharic.
func Notice(kind NoticeKind, locale string) string {
	language, _, _ := strings.Cut(strings.ReplaceAll(locale, "_", "-"), "-")
	if strings.EqualFold(language, "am") {
		return amharic(kind)
	}
	return english(kind)
}

func english(kind NoticeKind) string {
	switch kind {
	case NoticeUnavailable:
		return "The service is not available right now. Please try again later."
	case NoticeExpired:
		return "This session has ended. Please start again."
	case NoticeReplaced:
		return "You started a newer session, so this one has ended."
	case NoticeMessageFollows:
		return "This is taking longer than usual. You will get a message with the result."
	case NoticeInvalid:
		return "This answer is not valid. Please try again."
	case NoticeError:
	}
	return "Something went wrong. Please check the result before you try again."
}

func amharic(kind NoticeKind) string {
	switch kind {
	case NoticeUnavailable:
		return "አገልግሎቱ አሁን አይገኝም። እባክዎ ቆይተው እንደገና ይሞክሩ።"
	case NoticeExpired:
		return "ክፍለ ጊዜው አልቋል። እባክዎ እንደገና ይጀምሩ።"
	case NoticeReplaced:
		return "አዲስ ክፍለ ጊዜ ስለጀመሩ ይህኛው ተዘግቷል።"
	case NoticeMessageFollows:
		return "ሂደቱ ጊዜ እየወሰደ ነው። ውጤቱ በመልእክት ይደርስዎታል።"
	case NoticeInvalid:
		return "ያስገቡት መልስ ትክክል አይደለም። እባክዎ እንደገና ይሞክሩ።"
	case NoticeError:
	}
	return "ስህተት ተፈጥሯል። እንደገና ከመሞከርዎ በፊት ውጤቱን ያረጋግጡ።"
}
