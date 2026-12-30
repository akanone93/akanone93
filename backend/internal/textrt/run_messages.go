// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"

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
		if c.recorded("props") || (raw != nil && !secretEntry(c.env, raw, key)) {
			e.Attributes["props."+key] = textOf(v)
		}
	}
	c.session.emit(ctx, e)
	return actionResult{}, nil
}

// secretEntry says whether a field of an object of which something is never
// recorded reads a sensitive value, the event or what a step made of it, or
// cannot be told from the others.
func secretEntry(env evalEnv, v *valueModel, name string) bool {
	for _, x := range v.entries {
		if x.name == name {
			return env.readsSensitive(x.value) || x.value.readsRoot("event", "steps")
		}
	}
	return true
}

// runtimeText is what a person sees of an error no handler took: the line a
// device shows (RT-021).
func (s *Session) runtimeText(k fbs.ErrorKind) string {
	switch k {
	case fbs.ErrorKindNetwork, fbs.ErrorKindTimeout, fbs.ErrorKindPermission:
		return s.deviceText("plux.action." + kindName(k))
	default:
		return s.deviceText("plux.action.error")
	}
}
