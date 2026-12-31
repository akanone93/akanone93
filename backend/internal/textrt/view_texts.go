// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"strings"
	"sync"

	"github.com/nightCode42/plux3/backend/internal/l10n/pluxdata"
)

// viewText is a text of the runtime itself that only a text channel shows.
type viewText uint8

const (
	textInApp viewText = iota
	textDone
	textChanged
	textChoose
	textYes
	textNo
	textOptional
	textFailed
	textPINRefused
	textNotAccepted
	textAgain
	textPINVisible
	textPIN
	textValue
	textRequired
	textAmount
	textDate
	textDateHint
	textTime
	textTimeHint
	textDigits
	textCharacters
	textNumberBetween
	textNumberStep
	textNoMatch
	textBack
	textClose
	textMore
	textFinish
	textStepDone
	textStepCurrent
	textStepPending
	textStepFailed
	textSendLink
	textLinkSent
	textSwitchedOff
	textLanguage
	textConsent
	textLeave
	textGoodbye
	textInterrupted
)

// viewTexts are the texts in the languages the runtime speaks on a text
// channel.
var viewTexts = [...]struct{ en, am string }{
	textInApp:         {"This is available in the app.", "ይህ በመተግበሪያው ውስጥ ይገኛል።"},
	textDone:          {"Done.", "ተጠናቅቋል።"},
	textChanged:       {"This screen has changed. Please choose again.", "ይህ ገጽ ተቀይሯል። እባክዎ እንደገና ይምረጡ።"},
	textChoose:        {"Choose one of the options.", "ከአማራጮቹ አንዱን ይምረጡ።"},
	textYes:           {"Yes", "አዎ"},
	textNo:            {"No", "አይ"},
	textOptional:      {"optional", "አማራጭ"},
	textFailed:        {"That did not work. Try again.", "አልተሳካም። እንደገና ይሞክሩ።"},
	textNotAccepted:   {"That was not accepted.", "ተቀባይነት አላገኘም።"},
	textAgain:         {"Try again", "እንደገና ሞክር"},
	textPINRefused:    {"The PIN was not accepted.", "የሚስጥር ቁጥሩ ተቀባይነት አላገኘም።"},
	textPINVisible:    {"What you type can be seen on the screen.", "የሚጽፉት በስክሪኑ ላይ ይታያል።"},
	textPIN:           {"PIN", "የሚስጥር ቁጥር"},
	textValue:         {"Enter a value", "እሴት ያስገቡ"},
	textRequired:      {"This is required.", "ይህ ያስፈልጋል።"},
	textAmount:        {"Enter an amount such as {example}.", "እንደ {example} ያለ መጠን ያስገቡ።"},
	textDate:          {"Enter a date as DD/MM/YYYY.", "ቀኑን እንደ ቀን/ወር/ዓመት ያስገቡ።"},
	textDateHint:      {"DD/MM/YYYY", "ቀን/ወር/ዓመት"},
	textTime:          {"Enter a time as HH:MM.", "ሰዓቱን እንደ HH:MM ያስገቡ።"},
	textTimeHint:      {"HH:MM", "HH:MM"},
	textDigits:        {"{n} digits", "{n} አሃዞች"},
	textCharacters:    {"{n} characters", "{n} ቁምፊዎች"},
	textNumberBetween: {"Enter a number from {min} to {max}.", "ከ{min} እስከ {max} ቁጥር ያስገቡ።"},
	textNumberStep:    {"Enter a number from {min} to {max} in steps of {step}.", "ከ{min} እስከ {max} በ{step} ልዩነት ቁጥር ያስገቡ።"},
	textNoMatch:       {"Nothing matches that.", "የሚዛመድ ነገር የለም።"},
	textBack:          {"Back", "ተመለስ"},
	textClose:         {"Close", "ዝጋ"},
	textMore:          {"Show more", "ተጨማሪ አሳይ"},
	textFinish:        {"Finish", "ጨርስ"},
	textStepDone:      {"done", "ተጠናቋል"},
	textStepCurrent:   {"in progress", "በሂደት ላይ"},
	textStepPending:   {"to do", "ይቀራል"},
	textStepFailed:    {"failed", "አልተሳካም"},
	textSendLink:      {"Send me the link by SMS", "ሊንኩን በኤስኤምኤስ ላክልኝ"},
	textLinkSent:      {"The link was sent by SMS.", "ሊንኩ በኤስኤምኤስ ተልኳል።"},
	textSwitchedOff:   {"This is switched off at the moment. Please try again later.", "ይህ ለጊዜው አይሰራም። እባክዎ ቆይተው ይሞክሩ።"},
	textLanguage:      {"Language", "ቋንቋ"},
	textConsent:       {"May we record how you use this service, to improve it? You can use it either way.", "አገልግሎቱን ለማሻሻል አጠቃቀምዎን መመዝገብ እንችላለን? ባይፈቅዱም መጠቀም ይችላሉ።"},
	textLeave:         {"Exit", "ውጣ"},
	textGoodbye:       {"Goodbye.", "ደህና ይሁኑ።"},
	textInterrupted:   {"{app}: you left before the end. Part of what you asked for may be done. Please check before you do it again.", "{app}፦ ከመጨረሻው በፊት ወጥተዋል። ከጠየቁት የተወሰነው ተፈጽሞ ሊሆን ይችላል። ከመድገምዎ በፊት ያረጋግጡ።"},
}

// text gives a text of the runtime in the session's language, else in
// English. Arguments are pairs of a placeholder's name and its value.
func (s *Session) text(t viewText, args ...string) string {
	out := viewTexts[t].en
	if language, _, _ := strings.Cut(s.locale.tag, "-"); language == "am" {
		out = viewTexts[t].am
	}
	return fillText(out, args...)
}

func fillText(text string, args ...string) string {
	for i := 0; i+1 < len(args); i += 2 {
		text = strings.ReplaceAll(text, "{"+args[i]+"}", args[i+1])
	}
	return text
}

// deviceStrings are the texts a device runtime shows too, by locale and key.
// They are read once and never change.
var deviceStrings = sync.OnceValue(func() map[string]map[string]string {
	out := map[string]map[string]string{}
	for _, tag := range pluxdata.Locales() {
		data, err := pluxdata.Strings(tag)
		if err != nil {
			continue
		}
		texts := map[string]string{}
		if json.Unmarshal(data, &texts) == nil {
			out[tag] = texts
		}
	}
	return out
})

// deviceText gives a text that a device shows in the same place, in the
// session's language or the next one of its chain that has it.
func (s *Session) deviceText(key string, args ...string) string {
	for _, tag := range append([]string{s.locale.tag}, append(s.locale.chain, fallbackLocale)...) {
		if text, ok := deviceStrings()[tag][key]; ok {
			return fillText(text, args...)
		}
	}
	return ""
}
