// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"net/url"
	"regexp"
	"slices"
	"strings"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// hostText is a text the actions of this file and of host_identity.go show
// themselves, in the languages of viewTexts.
type hostText struct{ en, am string }

func textConfirm() hostText {
	return hostText{"Confirm the payment", "ክፍያውን ያረጋግጡ"}
}
func textAttempts() hostText { return hostText{"Attempts left:", "የቀሩ ሙከራዎች፦"} }
func textSum() hostText      { return hostText{"Amount:", "መጠን፦"} }
func textPayee() hostText    { return hostText{"To:", "ተቀባይ፦"} }
func textSent() hostText {
	return hostText{"We have sent you an SMS.", "ኤስኤምኤስ ተልኮልዎታል።"}
}

// say gives the text in the session's language, English for one the runtime
// does not have.
func (s *Session) say(t hostText) string {
	if lang, _, _ := strings.Cut(s.locale.tag, "-"); lang == "am" {
		return t.am
	}
	return t.en
}

// The messaging capabilities (CHN-027).
const (
	capabilitySMS          = "sms"
	capabilityAnyRecipient = "sms.anyRecipient"
)

func (c *actionCall) may(capability string) bool {
	return c.plugin != nil && slices.Contains(c.plugin.messaging, capability)
}

func errSMS(format string, args ...any) error {
	return stepError(kindPermission, plxerr.SMSNotAllowed, format, args...)
}

// recipient is a number in E.164 form.
var recipient = regexp.MustCompile(`^\+[1-9][0-9]{6,14}$`)

// runSendSMS sends a template of the plugin (CHN-027). The host checks the
// same rules again, with consent and the limits.
func runSendSMS(ctx context.Context, c *actionCall) (actionResult, error) {
	key, err := c.text("template")
	if err != nil {
		return actionResult{}, err
	}
	if !c.may(capabilitySMS) {
		return actionResult{}, errSMS("sendSms: the plugin does not have the capability %s", capabilitySMS)
	}
	// An SMS is stored in clear by operators and phones (SCH-012).
	if c.sensitive["params"] {
		return actionResult{}, errSMS("sendSms: a sensitive value is not sent by SMS")
	}
	m := TemplateSMS{Plugin: c.plugin.key, Template: key, IdempotencyKey: c.key}
	if to := c.input["to"]; to != nil {
		number, ok := to.(string)
		if !ok || !recipient.MatchString(number) {
			return actionResult{}, invalidInput("sendSms: to is not a number in E.164 form")
		}
		if !c.may(capabilityAnyRecipient) {
			return actionResult{}, errSMS("sendSms: the plugin does not have the capability %s", capabilityAnyRecipient)
		}
		m.To = number
	}
	t, ok := c.plugin.templates[key]
	if !ok {
		return actionResult{}, invalidInput("sendSms: the plugin has no template %s", key)
	}
	given, _ := c.input["params"].(pxl.Map)
	if err := c.render(t, given, &m); err != nil {
		return actionResult{}, err
	}
	if err := c.session.host.SendSMS(ctx, m); err != nil {
		return actionResult{}, hostError("sendSms", err, plxerr.SMSNotAllowed, kindCustom)
	}
	return actionResult{}, nil
}

// render types the parameters of a template and writes its text in the
// session's language.
func (c *actionCall) render(t *templateModel, given pxl.Map, m *TemplateSMS) error {
	params, err := c.session.checkParams("template "+t.key, t.params, given)
	if err != nil {
		return invalidInput("sendSms: the parameters do not fit template %s", t.key)
	}
	env := evalEnv{session: c.session, owner: &c.plugin.ownerModel, app: c.env.app, plugin: c.env.plugin}
	text, err := eval(t.text, env.with("params", params))
	if err != nil {
		return invalidInput("sendSms: the text of template %s could not be written", t.key)
	}
	message, ok := text.(string)
	if !ok || message == "" {
		return invalidInput("sendSms: template %s has no text", t.key)
	}
	m.Text, m.Params = message, make(map[string]json.RawMessage, len(params))
	for _, d := range t.params {
		data, err := json.Marshal(pxl.ToJSON(d.typ, params[d.name]))
		if err != nil {
			return invalidInput("sendSms: a parameter of template %s has no JSON form", t.key)
		}
		m.Params[d.name] = data
	}
	return nil
}

// sendContent sends what a device would open, share or copy to the person's
// own number, but no sensitive value (SCH-012).
func (c *actionCall) sendContent(ctx context.Context, what, text string) (actionResult, error) {
	ch := c.session.rel.app.channel
	switch {
	case (ch == nil || !ch.handoff) && !c.may(capabilitySMS):
		return actionResult{}, errSMS("%s: the app does not hand over by SMS and the plugin does not have the capability %s", what, capabilitySMS)
	case c.anySensitive():
		return actionResult{}, errSMS("%s: a sensitive value is not sent by SMS", what)
	}
	if err := c.session.host.SendSMS(ctx, TemplateSMS{Plugin: c.pluginKey(), Text: text, IdempotencyKey: c.key}); err != nil {
		return actionResult{}, hostError(what, err, plxerr.SMSNotAllowed, kindCustom)
	}
	return actionResult{}, nil
}

// handOver sends what a device would have shown, and says so in the next
// screen.
func (c *actionCall) handOver(ctx context.Context, what, text string) (actionResult, error) {
	res, err := c.sendContent(ctx, what, text)
	if err == nil {
		c.session.addNotice(c.session.say(textSent()), false)
	}
	return res, err
}

// runOpenURL sends an address the plugin may open (SEC-080).
func runOpenURL(ctx context.Context, c *actionCall) (actionResult, error) {
	target, err := c.text("url")
	if err != nil {
		return actionResult{}, err
	}
	u, err := url.Parse(target)
	if err != nil || u.Scheme != "https" || u.User != nil || !c.mayOpen(u) {
		return actionResult{}, stepError(kindPermission, plxerr.OpenURLBlocked, "openUrl: the address is not on an https domain the plugin declares")
	}
	return c.handOver(ctx, "openUrl", u.String())
}

func (c *actionCall) mayOpen(u *url.URL) bool {
	host := strings.ToLower(u.Hostname())
	if ch := c.session.rel.app.channel; ch != nil && ch.appLink != "" {
		if own, err := url.Parse(ch.appLink); err == nil && own.Host != "" && strings.EqualFold(own.Host, u.Host) {
			return true
		}
	}
	return host != "" && c.plugin != nil && slices.ContainsFunc(c.plugin.domains, func(d string) bool {
		if suffix, wild := strings.CutPrefix(d, "*"); wild {
			return strings.HasSuffix(host, suffix) && len(host) > len(suffix)
		}
		return host == d
	})
}

func runShare(ctx context.Context, c *actionCall) (actionResult, error) {
	if c.input["file"] != nil {
		return actionResult{}, stepError(kindCustom, plxerr.ChannelElementRefused, "share: a text channel has no files")
	}
	var parts []string
	for _, name := range []string{"text", "url"} {
		if c.input[name] == nil {
			continue
		}
		s, err := c.text(name)
		if err != nil {
			return actionResult{}, err
		}
		if s != "" {
			parts = append(parts, s)
		}
	}
	if len(parts) == 0 {
		return actionResult{}, invalidInput("share: nothing to share")
	}
	return c.handOver(ctx, "share", strings.Join(parts, "\n"))
}

func runCopyToClipboard(ctx context.Context, c *actionCall) (actionResult, error) {
	text, err := c.text("text")
	if err != nil {
		return actionResult{}, err
	}
	for _, p := range c.session.pages {
		if p.state == c.env.page && p.model.secure {
			return actionResult{}, stepError(kindPermission, plxerr.ClipboardBlocked, "copyToClipboard: nothing is copied from a secure page")
		}
	}
	if limit := c.session.rel.limits.Get(limits.DeviceClipboardChars); int64(utf8.RuneCountInString(text)) > limit {
		return actionResult{}, stepError(kindValidation, plxerr.ClipboardBlocked, "copyToClipboard: the text is over %s = %d", limits.DeviceClipboardChars, limit)
	}
	if text == "" {
		return actionResult{}, invalidInput("copyToClipboard: there is no text to send")
	}
	return c.handOver(ctx, "copyToClipboard", text)
}

// runSendAppLink sends the link that opens the app (CHN-008). The page that
// offers it says that it was sent.
func runSendAppLink(ctx context.Context, c *actionCall) (actionResult, error) {
	ch := c.session.rel.app.channel
	if ch == nil || ch.appLink == "" {
		return actionResult{}, errSMS("sendAppLink: the app has no link")
	}
	return c.sendContent(ctx, "sendAppLink", ch.appLink)
}
