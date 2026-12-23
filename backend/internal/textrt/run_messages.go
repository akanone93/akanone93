// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// addNotice adds a line to the next screen, once.
func (s *Session) addNotice(text string, sensitive bool) {
	n := notice{Text: text, sensitive: sensitive}
	if text == "" || (len(s.notices) > 0 && s.notices[len(s.notices)-1] == n) {
		return
	}
	s.notices = append(s.notices, n)
}

// runMessage shows the text of a snackbar, a toast or an announcement as a
// line of the next screen. The button of a snackbar has no place there.
func runMessage(_ context.Context, c *actionCall) (actionResult, error) {
	text, ok := c.input["message"].(string)
	if !ok {
		return actionResult{}, fail(plxerr.ActionValueInvalid, "%s: message is not a string", c.action.Name)
	}
	c.session.addNotice(text, c.sensitive["message"])
	return actionResult{}, nil
}

// runTrackEvent records an event of the app's own (ANL-001). Properties
// that read a sensitive value are left out (ANL-003).
func runTrackEvent(ctx context.Context, c *actionCall) (actionResult, error) {
	name, ok := c.input["name"].(string)
	if !ok {
		return actionResult{}, fail(plxerr.ActionValueInvalid, "trackEvent: name is not a string")
	}
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	e := Event{Name: "custom", Attributes: map[string]string{"name": name}}
	if c.plugin != nil {
		e.Plugin = c.plugin.key
	}
	if at.run.page != nil {
		e.Page = at.run.page.model.route
	}
	props, _ := c.input["props"].(pxl.Map)
	raw := c.raw("props")
	for key, v := range props {
		if !c.sensitive["props"] || (raw != nil && !secretEntry(c.env, raw, key)) {
			e.Attributes["props."+key] = textOf(v)
		}
	}
	c.session.host.Emit(ctx, e)
	return actionResult{}, nil
}

// secretEntry says whether a field of an object reads a sensitive value, or
// cannot be told from the others.
func secretEntry(env evalEnv, v *valueModel, name string) bool {
	for _, x := range v.entries {
		if x.name == name {
			return env.readsSensitive(x.value)
		}
	}
	return true
}

// ownText names a text of the runtime itself.
type ownText int

const (
	textError ownText = iota
	textNetwork
	textPermission
	textTimeout
	textInvalid
	textUnchecked
)

// ownTexts are the runtime's own lines by language (I18N-004). They are the
// device's, from schema/l10n/plux.
var ownTexts = map[string]map[ownText]string{
	"en": {
		textError:      "Something went wrong. Please try again.",
		textNetwork:    "Check your connection and try again.",
		textPermission: "Permission is needed to do this.",
		textTimeout:    "This is taking too long. Please try again.",
		textInvalid:    "Invalid",
		textUnchecked:  "Could not be checked",
	},
	"am": {
		textError:      "የሆነ ችግር ተፈጥሯል። እባክዎ እንደገና ይሞክሩ።",
		textNetwork:    "ግንኙነትዎን ያረጋግጡ እና እንደገና ይሞክሩ።",
		textPermission: "ይህን ለማድረግ ፈቃድ ያስፈልጋል።",
		textTimeout:    "ይህ በጣም ረጅም ጊዜ እየወሰደ ነው። እባክዎ እንደገና ይሞክሩ።",
		textInvalid:    "ልክ ያልሆነ",
		textUnchecked:  "ማረጋገጥ አልተቻለም",
	},
}

// ownText is a text of the runtime in the session's language, else English.
func (s *Session) ownText(t ownText) string {
	language, _, _ := strings.Cut(s.locale.tag, "-")
	texts, ok := ownTexts[language]
	if !ok {
		texts = ownTexts[fallbackLocale]
	}
	return texts[t]
}

// runtimeText is what a person sees of an error no handler took.
func (s *Session) runtimeText(k fbs.ErrorKind) string {
	switch k {
	case fbs.ErrorKindNetwork:
		return s.ownText(textNetwork)
	case fbs.ErrorKindTimeout:
		return s.ownText(textTimeout)
	case fbs.ErrorKindPermission:
		return s.ownText(textPermission)
	default:
		return s.ownText(textError)
	}
}
