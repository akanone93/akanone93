// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"encoding/json"
	"maps"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"unicode/utf8"

	flatbuffers "github.com/google/flatbuffers/go"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// The features only the executor of a text channel needs (CHN-032). They are
// listed in ChannelSettings, never in the features a device reads.
const (
	textBase        = "text.v1"
	textAlternative = "text.alternative.v1"
)

// messagingSMSFeature marks a bundle with a sendSms step, so a runtime that
// cannot run one refuses the bundle (CHN-027, BND-008). No released runtime
// version brings it, so it is a marker.
const messagingSMSFeature = "messaging.sms"

// sendSMSAction is the action that sends a declared template (CHN-027).
const sendSMSAction = "sendSms"

// nodeChannel is a node's checked settings on a text channel.
type nodeChannel struct {
	hide        bool
	label, text *value
}

// stepChannel is how a text channel runs a step: skipped, or as alt.
type stepChannel struct {
	hide bool
	alt  *step
}

// channelTexts are the checked strings of the app or a plugin on a channel.
type channelTexts struct {
	label, title, more, back, home *value
	menu                           []*value // by entry of homeMenu
}

// pluginOnUSSD reports whether the plugin is offered on the USSD channel.
func pluginOnUSSD(pl *plugin) bool {
	c := pl.doc.Channels
	return c != nil && c.Ussd != nil && c.Ussd.Enabled
}

// channelOn reports whether channel data is written for what pl owns; a nil
// pl is the app, on when it has settings or any plugin is on.
func (u *unit) channelOn(pl *plugin) bool {
	if pl != nil {
		return pluginOnUSSD(pl)
	}
	c := u.project.App.Doc.Channels
	return c != nil && c.Ussd != nil || slices.ContainsFunc(u.plugins, pluginOnUSSD)
}

// pageChannel returns the page's USSD settings, or nil.
func pageChannel(pg *page) *schema.PageChannel {
	if c := pg.doc.Channels; c != nil {
		return c.Ussd
	}
	return nil
}

func pageOnly(pg *page) bool {
	c := pageChannel(pg)
	return c != nil && c.Only != nil && *c.Only
}

func pageExcluded(pg *page) bool {
	c := pageChannel(pg)
	return c != nil && c.Exclude != nil && *c.Exclude
}

// nodeAlternative returns the subtree that takes a node's place, or nil.
func nodeAlternative(doc *schema.Node) *schema.Node {
	if c := doc.Channels; c != nil && c.Ussd != nil {
		return c.Ussd.Alternative
	}
	return nil
}

func stepSettings(st schema.Step) *schema.StepChannel {
	if st.Channels != nil {
		return st.Channels.Ussd
	}
	return nil
}

// buildAlternative builds the subtree that takes n's place on the channel.
// Its nodes are never built by a device, and in a plugin that is off its
// inline graphs stay out of the bundle, which must not change.
func (u *unit) buildAlternative(n *node, o owner, all *[]*node) {
	alt := nodeAlternative(n.doc)
	if alt == nil {
		return
	}
	pl := o.plugin()
	start, graphs := len(*all), len(u.inlineGraphs(pl))
	n.alternative = u.buildNode(o, alt, n, "", n.ptr+"/channels/ussd/alternative", all)
	for _, c := range (*all)[start:] {
		c.offDevice = true
	}
	if !u.channelOn(pl) {
		for _, g := range u.inlineGraphs(pl)[graphs:] {
			g.unwritten = true
		}
	}
}

func (u *unit) inlineGraphs(pl *plugin) []*graph {
	if pl != nil {
		return pl.inline
	}
	return u.appGraphs
}

// unused runs check; when drop is set, what it checks is left out of the
// bundle, so the features, icons and device uses it records are forgotten
// and the bundle does not change (CHN-007, CMP-002).
func (u *unit) unused(drop bool, check func()) {
	if !drop {
		check()
		return
	}
	features := map[*plugin]map[string]bool{}
	for pl, set := range u.features {
		features[pl] = maps.Clone(set)
	}
	used := map[*plugin]map[icons.Set]map[string]bool{}
	for pl, bySet := range u.icons {
		used[pl] = map[icons.Set]map[string]bool{}
		for set, names := range bySet {
			used[pl][set] = maps.Clone(names)
		}
	}
	uses := len(u.deviceUses)
	check()
	u.features, u.icons, u.deviceUses = features, used, u.deviceUses[:uses]
}

// writtenGraphs drops the graphs that only a left-out alternative uses.
func writtenGraphs(gs []*graph) []*graph {
	return slices.DeleteFunc(gs, func(g *graph) bool { return g.unwritten })
}

// nodeChannelExprs type-checks the strings of a node on the channel.
func (t *typer) nodeChannelExprs(n *node, s *scope, from, file string) {
	if c := n.doc.Channels; c != nil && c.Ussd != nil {
		t.compileAll(c.Ussd.Label, s, from, file, n.ptr+"/channels/ussd/label")
		t.compileAll(c.Ussd.Text, s, from, file, n.ptr+"/channels/ussd/text")
	}
}

// checkNodeChannel checks a node's settings on the channel (CHN-006).
func (u *unit) checkNodeChannel(n *node, c vctx) {
	s := n.doc.Channels
	if s == nil || s.Ussd == nil {
		return
	}
	ch := &nodeChannel{hide: s.Ussd.Hide != nil && *s.Ussd.Hide}
	for _, f := range []struct {
		name string
		raw  json.RawMessage
		dst  **value
	}{{"label", s.Ussd.Label, &ch.label}, {"text", s.Ussd.Text, &ch.text}} {
		if len(f.raw) > 0 {
			fc := c
			fc.ptr = n.ptr + "/channels/ussd/" + f.name
			*f.dst = u.checkRaw(fc, f.raw, &texpr{name: "string"})
		}
	}
	if n.offDevice && s.Ussd.Alternative != nil && n.parent != nil && n.parent.alternative == n {
		u.report(plxerr.ChannelAlternativeInvalid, c.file, n.ptr+"/channels/ussd/alternative", "an alternative has no alternative of its own")
	}
	if u.channelOn(n.owner.plugin()) && (ch.hide || ch.label != nil || ch.text != nil || n.alternative != nil) {
		n.channel = ch
	}
}

// nodeChannelVector writes a node's channel settings; 0 when it has none.
func nodeChannelVector(e *valueEnc, n *node) flatbuffers.UOffsetT {
	ch := n.channel
	if ch == nil {
		return 0
	}
	b := e.b
	label, text := e.value(ch.label), e.value(ch.text)
	fbs.NodeChannelStart(b)
	fbs.NodeChannelAddChannel(b, fbs.TextChannelUssd)
	fbs.NodeChannelAddHide(b, ch.hide)
	addOptional(b, label, fbs.NodeChannelAddLabel)
	addOptional(b, text, fbs.NodeChannelAddText)
	if n.alternative != nil && !n.alternative.removed {
		fbs.NodeChannelAddAlternative(b, n.alternative.index)
	}
	return offsetVector(b, []flatbuffers.UOffsetT{fbs.NodeChannelEnd(b)})
}

// stepChannelInputs type-checks the inputs of a step's alternative action in
// the step's own scope.
func (t *typer) stepChannelInputs(g *graph, i int, s *scope, from string) {
	ch := stepSettings(g.steps[i])
	if ch == nil || ch.Alternative == nil {
		return
	}
	st := g.steps[i]
	st.Action, st.Input = ch.Alternative.Action, ch.Alternative.Input
	t.inputsAt(g, st, s, from, g.ptr+plxerr.Pointer("steps", strconv.Itoa(i), "channels", "ussd", "alternative"))
}

// checkStepChannel checks how the channel runs a step (CHN-006): its inputs
// are checked as a step's own, and it keeps the step's edges.
func (u *unit) checkStepChannel(g *graph, i int, out *step) {
	ch := stepSettings(g.steps[i])
	if ch == nil {
		return
	}
	ptr := g.ptr + plxerr.Pointer("steps", strconv.Itoa(i), "channels", "ussd")
	sc := &stepChannel{hide: ch.Hide != nil && *ch.Hide}
	if alt := ch.Alternative; alt != nil {
		a, ok := registry.LookupAction(alt.Action)
		apt := ptr + "/alternative"
		switch {
		case sc.hide:
			u.report(plxerr.ChannelAlternativeInvalid, g.file, apt, "a step is hidden or has an alternative, not both")
		case !ok:
			u.report(plxerr.ChannelAlternativeInvalid, g.file, apt+"/action", "no built-in action is named %q", alt.Action)
		case a.On(registry.ChannelUSSD).Class == registry.ClassBlocked:
			u.report(plxerr.ChannelAlternativeInvalid, g.file, apt+"/action", "action %s cannot run on the channel", a.Name)
		default:
			// The inputs are read through the step they replace, so the
			// checks that look at a step's inputs see the alternative's.
			with := *g
			with.steps = slices.Clone(g.steps)
			with.steps[i].Action, with.steps[i].Input = alt.Action, alt.Input
			for _, name := range sortedKeys(alt.Input) {
				u.scanRefs(graphFrom(g), g.file, apt+plxerr.Pointer("input", name), alt.Input[name])
			}
			sc.alt = &step{ptr: apt, id: out.id, action: a.ID, inputs: u.checkInputs(&with, &a, alt.Input, apt)}
			if stateWrites[a.Name] {
				u.checkStateWrite(&with, a.Name, alt.Input, apt)
			}
			if a.Name == sendSMSAction {
				u.checkSendSMS(g, alt.Input, apt)
			}
		}
	}
	if u.channelOn(g.plugin) && (sc.hide || sc.alt != nil) {
		out.ussd = sc
	}
}

// stepChannelVector writes a step's channel settings; 0 when it has none.
func stepChannelVector(e *valueEnc, s *step) flatbuffers.UOffsetT {
	sc := s.ussd
	if sc == nil {
		return 0
	}
	b := e.b
	var action uint32
	var inputs, redact flatbuffers.UOffsetT
	if sc.alt != nil {
		action, inputs, redact = sc.alt.action, propVector(e, sc.alt.inputs), redactVector(b, sc.alt.redact)
	}
	fbs.StepChannelStart(b)
	fbs.StepChannelAddChannel(b, fbs.TextChannelUssd)
	fbs.StepChannelAddHide(b, sc.hide)
	fbs.StepChannelAddAction(b, action)
	addOptional(b, inputs, fbs.StepChannelAddInput)
	addOptional(b, redact, fbs.StepChannelAddRedact)
	return offsetVector(b, []flatbuffers.UOffsetT{fbs.StepChannelEnd(b)})
}

// stepAndAlternative returns a step and, when it has one, the step the
// channel runs instead.
func stepAndAlternative(s *step) []*step {
	if s.ussd != nil && s.ussd.alt != nil {
		return []*step{s, s.ussd.alt}
	}
	return []*step{s}
}

// pageChannelExprs type-checks a page's title on the channel.
func (t *typer) pageChannelExprs(pg *page, s *scope) {
	if c := pageChannel(pg); c != nil {
		t.compileAll(c.Title, s, pg.doc.ID, pg.file, "/channels/ussd/title")
	}
}

// checkPageChannel checks how the channel treats a page (CHN-007).
func (u *unit) checkPageChannel(pg *page) {
	c := pageChannel(pg)
	if c == nil {
		return
	}
	if len(c.Title) > 0 {
		pg.channelTitle = u.checkRaw(vctx{file: pg.file, ptr: "/channels/ussd/title", scope: pg.scope, pl: pg.plugin, code: plxerr.PropTypeMismatch, from: pg.doc.ID}, c.Title, &texpr{name: "string"})
		u.scanRefs(pg.doc.ID, pg.file, "/channels/ussd/title", c.Title)
	}
}

// pageChannelVector writes a page's channel settings; 0 when it has none.
func pageChannelVector(e *valueEnc, pg *page) flatbuffers.UOffsetT {
	c := pageChannel(pg)
	if c == nil || !pluginOnUSSD(pg.plugin) {
		return 0
	}
	b := e.b
	title := e.value(pg.channelTitle)
	if !pageExcluded(pg) && !pageOnly(pg) && title == 0 {
		return 0
	}
	fbs.PageChannelStart(b)
	fbs.PageChannelAddChannel(b, fbs.TextChannelUssd)
	fbs.PageChannelAddExclude(b, pageExcluded(pg))
	fbs.PageChannelAddOnly(b, pageOnly(pg))
	addOptional(b, title, fbs.PageChannelAddTitle)
	return offsetVector(b, []flatbuffers.UOffsetT{fbs.PageChannelEnd(b)})
}

// channelTextRaws lists the strings of the app and plugins on the channel
// with where each stands; they are checked over the app scope, as the tabs'
// labels are.
func (u *unit) channelTextRaws(visit func(pl *plugin, file, ptr string, raw json.RawMessage, set func(*channelTexts, *value))) {
	if c := u.project.App.Doc.Channels; c != nil && c.Ussd != nil {
		a := c.Ussd
		visit(nil, "app.json", "/channels/ussd/title", a.Title, func(t *channelTexts, v *value) { t.title = v })
		for i, m := range a.HomeMenu {
			visit(nil, "app.json", plxerr.Pointer("channels", "ussd", "homeMenu", strconv.Itoa(i), "label"), m.Label,
				func(t *channelTexts, v *value) {
					if t.menu == nil {
						t.menu = make([]*value, len(a.HomeMenu))
					}
					t.menu[i] = v
				})
		}
		if k := a.Controls; k != nil {
			visit(nil, "app.json", "/channels/ussd/controls/more", k.More, func(t *channelTexts, v *value) { t.more = v })
			visit(nil, "app.json", "/channels/ussd/controls/back", k.Back, func(t *channelTexts, v *value) { t.back = v })
			visit(nil, "app.json", "/channels/ussd/controls/home", k.Home, func(t *channelTexts, v *value) { t.home = v })
		}
	}
	for _, pl := range u.plugins {
		if c := pl.doc.Channels; c != nil && c.Ussd != nil {
			visit(pl, pl.file, "/channels/ussd/label", c.Ussd.Label, func(t *channelTexts, v *value) { t.label = v })
		}
	}
}

// channelTextExprs type-checks the strings of the app and plugins, and the
// SMS templates, whose only root is params.
func (t *typer) channelTextExprs() {
	u := t.u
	u.channelTextRaws(func(pl *plugin, file, ptr string, raw json.RawMessage, _ func(*channelTexts, *value)) {
		from := u.project.App.Doc.ID
		if pl != nil {
			from = pl.doc.ID
		}
		t.compileAll(raw, u.appScope, from, file, ptr)
	})
	for _, pl := range u.plugins {
		for i, tpl := range pl.doc.SmsTemplates {
			if len(undeclaredParams(tpl)) > 0 {
				continue // reported as PLX-2405, and not checked further
			}
			t.compileAll(tpl.Text, u.templateScope(pl, tpl), pl.doc.ID, pl.file, templatePtr(i)+"/text")
		}
	}
}

// templateScope is the scope of a template's text: its own parameters.
func (u *unit) templateScope(pl *plugin, tpl schema.SmsTemplate) *scope {
	var fields [][2]string
	for _, p := range tpl.Params {
		if te, err := parseTypeExpr(p.Type); err == nil && u.typeKnown(pl, te) {
			fields = append(fields, [2]string{p.Name, te.String()})
		}
	}
	return &scope{
		plugin: pl, roots: map[string]string{"params": "PluxSmsParams"},
		synth: map[string]pxl.TypeSpec{"PluxSmsParams": objectType(fields)}, ids: map[string]map[string]string{"data": {}},
	}
}

func templatePtr(i int) string { return plxerr.Pointer("smsTemplates", strconv.Itoa(i)) }

// paramRead finds the parameters an expression reads.
var paramRead = regexp.MustCompile(`\bparams\.([A-Za-z_][A-Za-z0-9_]*)`)

// undeclaredReads lists the parameters src reads that params lacks.
func undeclaredReads(src string, params []schema.Param) []string {
	var out []string
	for _, m := range paramRead.FindAllStringSubmatch(src, -1) {
		if !slices.ContainsFunc(params, func(p schema.Param) bool { return p.Name == m[1] }) {
			out = append(out, m[1])
		}
	}
	return out
}

// undeclaredParams lists the parameters a template's text reads and does not
// declare.
func undeclaredParams(tpl schema.SmsTemplate) []string {
	var v any
	if json.Unmarshal(tpl.Text, &v) != nil {
		return nil
	}
	var out []string
	var walk func(v any)
	walk = func(v any) {
		switch x := v.(type) {
		case []any:
			for _, item := range x {
				walk(item)
			}
		case map[string]any:
			if src, ok := x["$expr"].(string); ok {
				out = append(out, undeclaredReads(src, tpl.Params)...)
			}
			for _, k := range sortedKeys(x) {
				walk(x[k])
			}
		}
	}
	walk(v)
	return out
}

// checkSMSTemplates checks every plugin's templates, whatever its channels:
// a device sends them too (CHN-027).
func (u *unit) checkSMSTemplates(pl *plugin) {
	tpls := pl.doc.SmsTemplates
	if limit := u.opts.Limits.Get(limits.SmsTemplatesPerPlugin); int64(len(tpls)) > limit {
		u.report(plxerr.SMSTemplateInvalid, pl.file, "/smsTemplates", "the plugin has %d SMS templates, above %s = %d", len(tpls), limits.SmsTemplatesPerPlugin, limit)
	}
	keys := map[string]bool{}
	for i, tpl := range tpls {
		ptr := templatePtr(i)
		u.claimID(tpl.ID, pl.file, ptr+"/id")
		if keys[tpl.Key] {
			u.report(plxerr.SMSTemplateInvalid, pl.file, ptr+"/key", "the template key %q is used twice", tpl.Key)
		}
		keys[tpl.Key] = true
		out := &smsTemplate{id: uuidBytes(tpl.ID), key: tpl.Key}
		for j, p := range tpl.Params {
			pptr := ptr + plxerr.Pointer("params", strconv.Itoa(j))
			u.claimID(p.ID, pl.file, pptr+"/id")
			out.params = append(out.params, u.checkParam(pl, p, pl.file, pptr, false))
		}
		if missing := undeclaredParams(tpl); len(missing) > 0 {
			u.report(plxerr.SMSTemplateInvalid, pl.file, ptr+"/text", "the template declares no parameter %q", missing[0])
			continue
		}
		var literal string
		if json.Unmarshal(tpl.Text, &literal) == nil {
			if n, limit := utf8.RuneCountInString(literal), u.opts.Limits.Get(limits.SmsTemplateChars); int64(n) > limit {
				u.report(plxerr.SMSTemplateInvalid, pl.file, ptr+"/text", "the text has %d characters, above %s = %d", n, limits.SmsTemplateChars, limit)
			}
		}
		out.text = u.checkRaw(vctx{file: pl.file, ptr: ptr + "/text", scope: u.templateScope(pl, tpl), pl: pl, code: plxerr.PropTypeMismatch, from: pl.doc.ID}, tpl.Text, &texpr{name: "string"})
		u.scanRefs(pl.doc.ID, pl.file, ptr+"/text", tpl.Text)
		u.smsTemplates = append(u.smsTemplates, u.measureSMS(pl, tpl, ptr))
		pl.templates = append(pl.templates, out)
	}
	slices.SortFunc(pl.templates, func(a, b *smsTemplate) int { return strings.Compare(a.key, b.key) })
}

// templateOf returns the plugin's template of a key.
func templateOf(pl *plugin, key string) (schema.SmsTemplate, bool) {
	if pl != nil {
		for _, t := range pl.doc.SmsTemplates {
			if t.Key == key {
				return t, true
			}
		}
	}
	return schema.SmsTemplate{}, false
}

// checkSendSMS checks a sendSms step: its template, the parameters it needs
// and the capabilities of the plugin (CHN-027, SEC-080).
func (u *unit) checkSendSMS(g *graph, input map[string]json.RawMessage, ptr string) {
	name := literalString(input["template"])
	tpl, ok := templateOf(g.plugin, name)
	switch {
	case !ok:
		u.report(plxerr.SMSTemplateInvalid, g.file, ptr+"/input/template", "sendSms names a template of its plugin literally; there is none named %q", name)
	case input["params"] == nil && slices.ContainsFunc(tpl.Params, func(p schema.Param) bool { return p.Required != nil && *p.Required && len(p.Default) == 0 }):
		u.report(plxerr.SMSTemplateInvalid, g.file, ptr, "template %q needs parameters", name)
	}
	var granted []schema.MessagingCapability
	if g.plugin != nil && g.plugin.doc.Capabilities != nil {
		granted = g.plugin.doc.Capabilities.Messaging
	}
	need := func(c schema.MessagingCapability) {
		if !slices.Contains(granted, c) {
			u.report(plxerr.DeviceCapabilityUndeclared, g.file, ptr+"/action",
				"sendSms needs the capability %q, which the plugin does not declare in capabilities.messaging", c)
		}
	}
	need(schema.MessagingCapabilitySms)
	if givenRaw(input, "to") {
		need(schema.MessagingCapabilitySmsAnyRecipient)
	}
}

// smsParams checks sendSms's params against the template's declaration.
func (u *unit) smsParams(g *graph, raw json.RawMessage, c vctx) *value {
	st := g.steps[stepIndex(c.ptr)]
	tpl, ok := templateOf(g.plugin, literalString(st.Input["template"]))
	if !ok {
		return u.inferred(c, raw) // the template input reports it
	}
	c.code = plxerr.SMSTemplateInvalid
	return u.namedValues(raw, tpl.Params, "SMS template "+strconv.Quote(tpl.Key), c,
		paramCodes{form: plxerr.SMSTemplateInvalid, missing: plxerr.SMSTemplateInvalid, unknown: plxerr.SMSTemplateInvalid})
}

// sensitiveToSMS reports a sendSms whose params read a sensitive value: an
// SMS stays readable with operators and on phones (SCH-012, CHN-027).
func (u *unit) sensitiveToSMS(g *graph, s *step, sensitive []string) {
	if a, _ := registry.LookupAction("sendSms"); s.action != a.ID {
		return
	}
	for _, in := range s.inputs {
		if in.name == "params" && readsSensitive(in.value, sensitive) {
			u.report(plxerr.SMSTemplateInvalid, g.file, in.ptr, "the parameters of an SMS must not read a sensitive value: operators and phones keep the message in clear")
		}
	}
}

// markMessaging records that the bundle of pl needs a runtime that sends SMS.
func (u *unit) markMessaging(pl *plugin) {
	set := u.features[pl]
	if set == nil {
		set = map[string]bool{}
		u.features[pl] = set
	}
	set[messagingSMSFeature+".v1"] = true
}

// checkChannels checks the channel settings of the app and the plugins and
// the references that a page of the channel only cannot take (CHN-007).
func (u *unit) checkChannels() {
	u.channelValues = map[*plugin]*channelTexts{}
	u.channelTextRaws(func(pl *plugin, file, ptr string, raw json.RawMessage, set func(*channelTexts, *value)) {
		if len(raw) == 0 {
			return
		}
		from := u.project.App.Doc.ID
		if pl != nil {
			from = pl.doc.ID
		}
		t := u.channelValues[pl]
		if t == nil {
			t = &channelTexts{}
			u.channelValues[pl] = t
		}
		set(t, u.checkRaw(vctx{file: file, ptr: ptr, scope: u.appScope, pl: pl, code: plxerr.PropTypeMismatch, from: from}, raw, &texpr{name: "string"}))
		u.scanRefs(from, file, ptr, raw)
	})
	for _, pl := range u.plugins {
		u.checkSMSTemplates(pl)
		u.checkChannelPages(pl)
		if pluginOnUSSD(pl) {
			u.checkEntryPage(pl)
		}
	}
	u.checkSecretPages()
	u.checkDevicePlaces()
	u.checkHomeMenu()
	u.checkRiskLimits()
}

func (u *unit) checkChannelPages(pl *plugin) {
	for _, pg := range pl.pages {
		switch {
		case pageOnly(pg) && pageExcluded(pg):
			u.report(plxerr.ChannelPageInvalid, pg.file, "/channels/ussd", "a page is excluded from the channel or shown only there, not both")
		case pageOnly(pg) && !pluginOnUSSD(pl):
			u.report(plxerr.ChannelPageInvalid, pg.file, "/channels/ussd/only", "the page is of the channel only, and its plugin is not enabled on it")
		}
	}
}

func (u *unit) checkEntryPage(pl *plugin) {
	ptr, id := "/channels/ussd/entryPage", pl.doc.Channels.Ussd.EntryPage
	if id == "" {
		ptr, id = "/entryPage", pl.doc.EntryPage
	}
	pg := u.pages[id]
	switch {
	case pg == nil || pg.plugin != pl:
		u.report(plxerr.ChannelPageInvalid, pl.file, ptr, "the entry page on the channel is a page of the plugin")
	case pageExcluded(pg):
		u.report(plxerr.ChannelPageInvalid, pl.file, ptr, "the entry page on the channel is excluded from it")
	case slices.ContainsFunc(pg.doc.Params, func(p schema.Param) bool { return p.Required != nil && *p.Required }):
		u.report(plxerr.ChannelPageInvalid, pl.file, ptr, "the entry page on the channel needs parameters, which the home menu cannot give")
	}
}

// checkDevicePlaces reports a page of the channel only where only a device
// could open it.
func (u *unit) checkDevicePlaces() {
	app := u.project.App.Doc
	route := func(name, ptr string) {
		if r := u.routes[name]; r != nil && r.page != nil && pageOnly(r.page) {
			u.report(plxerr.ChannelPageInvalid, "app.json", ptr, "route %q is a page of the channel only, which a device never opens", name)
		}
	}
	route(app.EntryRoute, "/entryRoute")
	if nav := app.Navigation; nav != nil {
		route(nav.NotFound, "/navigation/notFound")
		navigationRoutes(nav, route)
	}
	for _, pl := range u.plugins {
		for _, p := range []struct{ ptr, id string }{{"/entryPage", pl.doc.EntryPage}, {"/fallbackPage", pl.doc.FallbackPage}} {
			if pg := u.pages[p.id]; pg != nil && pageOnly(pg) {
				u.report(plxerr.ChannelPageInvalid, pl.file, p.ptr, "a device opens this page, and it is of the channel only")
			}
		}
	}
}

// navigationRoutes visits the routes of the deep links and shell tabs.
func navigationRoutes(nav *schema.NavigationPolicy, visit func(name, ptr string)) {
	if nav.DeepLinks != nil {
		for i, l := range nav.DeepLinks.Routes {
			visit(l.Route, plxerr.Pointer("navigation", "deepLinks", "routes", strconv.Itoa(i), "route"))
		}
	}
	for i, sh := range nav.Shells {
		for j, tab := range sh.Tabs {
			visit(tab.InitialRoute, plxerr.Pointer("navigation", "shells", strconv.Itoa(i), "tabs", strconv.Itoa(j), "initialRoute"))
		}
	}
}

func (u *unit) checkHomeMenu() {
	c := u.project.App.Doc.Channels
	if c == nil || c.Ussd == nil {
		return
	}
	for i, m := range c.Ussd.HomeMenu {
		ptr := plxerr.Pointer("channels", "ussd", "homeMenu", strconv.Itoa(i))
		switch {
		case (m.Plugin == "") == (m.Route == ""):
			u.report(plxerr.ChannelPageInvalid, "app.json", ptr, "a menu entry names a plugin or a route")
		case m.Plugin != "":
			if !slices.ContainsFunc(u.plugins, func(pl *plugin) bool { return pl.doc.ID == m.Plugin && pluginOnUSSD(pl) }) {
				u.report(plxerr.ChannelPageInvalid, "app.json", ptr+"/plugin", "no plugin enabled on the channel has this ID")
			}
		default:
			r := u.routes[m.Route]
			if r == nil || r.page == nil || !pluginOnUSSD(r.page.plugin) || pageExcluded(r.page) {
				u.report(plxerr.ChannelPageInvalid, "app.json", ptr+"/route", "route %q is no page of a plugin on the channel", m.Route)
			}
		}
	}
}

// hasOperation reports whether an enabled plugin, or one of its pages, has
// the data-source operation.
func (u *unit) hasOperation(ref string) bool {
	for _, pl := range u.plugins {
		if !pluginOnUSSD(pl) {
			continue
		}
		if _, op := u.operation(&graph{plugin: pl}, ref); op != nil {
			return true
		}
		for _, pg := range pl.pages {
			if _, op := u.operation(&graph{plugin: pl, page: pg}, ref); op != nil {
				return true
			}
		}
	}
	return false
}

func (u *unit) checkRiskLimits() {
	c := u.project.App.Doc.Channels
	if c == nil || c.Ussd == nil {
		return
	}
	for i, l := range c.Ussd.RiskLimits {
		ptr := plxerr.Pointer("channels", "ussd", "riskLimits", strconv.Itoa(i))
		if !u.hasOperation(l.DataSource + "." + l.Operation) {
			u.report(plxerr.ChannelPageInvalid, "app.json", ptr+"/operation", "no plugin on the channel has the operation %q of data source %q", l.Operation, l.DataSource)
		}
		for _, a := range []struct{ name, amount string }{{"maxAmount", l.MaxAmount}, {"maxAmountUnverifiedSim", l.MaxAmountUnverifiedSim}} {
			if a.name != "maxAmount" && a.amount == "" {
				continue
			}
			if d, err := decimal.Parse(a.amount); err != nil || d.Sign() < 0 {
				u.report(plxerr.ChannelPageInvalid, "app.json", ptr+"/"+a.name, "an amount is a non-negative decimal")
			}
		}
	}
}

// hasAlternative reports whether a subtree declares a node alternative. It
// reads documents, since a recompilation builds only the edited trees.
func hasAlternative(doc *schema.Node) bool {
	if nodeAlternative(doc) != nil {
		return true
	}
	sub := []*schema.Node{doc.Control}
	for i := range doc.Children {
		sub = append(sub, &doc.Children[i])
	}
	for _, name := range sortedKeys(doc.Variants) {
		arm := doc.Variants[name]
		sub = append(sub, &arm)
	}
	for _, name := range sortedKeys(doc.Slots) {
		fill := doc.Slots[name]
		sub = append(sub, fill.One)
		for i := range fill.Many {
			sub = append(sub, &fill.Many[i])
		}
	}
	return slices.ContainsFunc(sub, func(n *schema.Node) bool { return n != nil && hasAlternative(n) })
}

// textFeatures lists what the executor needs for the bundle of pl (nil for
// the app), sorted.
func (u *unit) textFeatures(pl *plugin) []string {
	comps, graphs := u.shared, u.appGraphs
	alt := false
	if pl != nil {
		comps, graphs = pl.components, pl.lowered
		alt = slices.ContainsFunc(pl.pages, func(pg *page) bool { return hasAlternative(&pg.doc.Root) })
	}
	alt = alt || slices.ContainsFunc(comps, func(c *component) bool { return hasAlternative(&c.doc.Root) }) ||
		slices.ContainsFunc(graphs, func(g *graph) bool {
			return slices.ContainsFunc(g.steps, func(st schema.Step) bool {
				s := stepSettings(st)
				return s != nil && s.Alternative != nil
			})
		})
	if alt {
		return []string{textAlternative, textBase}
	}
	return []string{textBase}
}

var (
	userDataModes = map[schema.UserDataMode]fbs.UserDataMode{
		schema.UserDataModePlux: fbs.UserDataModePlux, schema.UserDataModeInstitution: fbs.UserDataModeInstitution,
	}
	slowCallPolicies = map[schema.SlowCallPolicy]fbs.SlowCallPolicy{
		schema.SlowCallPolicyEnd: fbs.SlowCallPolicyEnd, schema.SlowCallPolicySms: fbs.SlowCallPolicySms,
	}
)

// channelTables writes the meta's channel settings and SMS templates of pl
// (nil for the app).
func (u *unit) channelTables(e *valueEnc, pl *plugin) (channels, templates flatbuffers.UOffsetT) {
	channels = u.channelSettings(e, pl)
	if pl != nil {
		templates = smsTemplateTables(e, pl.templates)
	}
	return channels, templates
}

// messagingVector writes what a plugin may send; 0 when it declares nothing.
func messagingVector(b *flatbuffers.Builder, caps []schema.MessagingCapability) flatbuffers.UOffsetT {
	if len(caps) == 0 {
		return 0
	}
	names := make([]string, len(caps))
	for i, c := range caps {
		names[i] = string(c)
	}
	return stringVector(b, names)
}

// channelSettings writes the meta's channel settings of pl, or of the app
// when pl is nil; 0 when it is on no channel.
func (u *unit) channelSettings(e *valueEnc, pl *plugin) flatbuffers.UOffsetT {
	if !u.channelOn(pl) {
		return 0
	}
	b := e.b
	features := stringVector(b, u.textFeatures(pl))
	texts := u.channelValues[pl]
	if texts == nil {
		texts = &channelTexts{}
	}
	var table flatbuffers.UOffsetT
	if pl != nil {
		table = pluginSettings(e, pl, texts, features)
	} else {
		table = u.appSettings(e, texts, features)
	}
	return offsetVector(b, []flatbuffers.UOffsetT{table})
}

func pluginSettings(e *valueEnc, pl *plugin, texts *channelTexts, features flatbuffers.UOffsetT) flatbuffers.UOffsetT {
	b := e.b
	label := e.value(texts.label)
	var only []*page
	for _, pg := range pl.pages {
		if pageOnly(pg) {
			only = append(only, pg)
		}
	}
	pages := pageEntryVector(b, only)
	entry := pl.doc.Channels.Ussd.EntryPage
	if entry == "" {
		entry = pl.doc.EntryPage
	}
	fbs.ChannelSettingsStart(b)
	fbs.ChannelSettingsAddChannel(b, fbs.TextChannelUssd)
	fbs.ChannelSettingsAddFeatures(b, features)
	addOptional(b, label, fbs.ChannelSettingsAddLabel)
	fbs.ChannelSettingsAddEntryPage(b, createUUID(b, entry))
	fbs.ChannelSettingsAddPages(b, pages)
	return fbs.ChannelSettingsEnd(b)
}

func (u *unit) appSettings(e *valueEnc, texts *channelTexts, features flatbuffers.UOffsetT) flatbuffers.UOffsetT {
	b := e.b
	a := &schema.AppChannel{}
	if c := u.project.App.Doc.Channels; c != nil && c.Ussd != nil {
		a = c.Ussd
	}
	title, more, back, home := e.value(texts.title), e.value(texts.more), e.value(texts.back), e.value(texts.home)
	menu := u.homeMenu(e, a.HomeMenu, texts.menu)
	limitsVec := riskLimits(b, a.RiskLimits)
	names := u.textKeys(b)
	var link flatbuffers.UOffsetT
	if a.AppLink != "" {
		link = b.CreateString(a.AppLink)
	}
	fbs.ChannelSettingsStart(b)
	fbs.ChannelSettingsAddChannel(b, fbs.TextChannelUssd)
	fbs.ChannelSettingsAddFeatures(b, features)
	fbs.ChannelSettingsAddTextOnly(b, a.Flutter != nil && !*a.Flutter)
	addOptional(b, title, fbs.ChannelSettingsAddTitle)
	addOptional(b, menu, fbs.ChannelSettingsAddHomeMenu)
	fbs.ChannelSettingsAddUserData(b, userDataModes[a.UserData])
	fbs.ChannelSettingsAddSlowCall(b, slowCallPolicies[a.SlowCall])
	fbs.ChannelSettingsAddConsent(b, a.Consent != nil && *a.Consent)
	addOptional(b, link, fbs.ChannelSettingsAddAppLink)
	fbs.ChannelSettingsAddHandoff(b, a.Handoff != nil && *a.Handoff)
	addOptional(b, more, fbs.ChannelSettingsAddMoreLabel)
	addOptional(b, back, fbs.ChannelSettingsAddBackLabel)
	addOptional(b, home, fbs.ChannelSettingsAddHomeLabel)
	addOptional(b, limitsVec, fbs.ChannelSettingsAddRiskLimits)
	addOptional(b, names, fbs.ChannelSettingsAddTextKeys)
	return fbs.ChannelSettingsEnd(b)
}

// homeMenu writes the menu in order without its hidden entries; 0 when the
// app declares none, which means every enabled plugin.
func (u *unit) homeMenu(e *valueEnc, entries []schema.ChannelMenuEntry, labels []*value) flatbuffers.UOffsetT {
	if len(entries) == 0 {
		return 0
	}
	b := e.b
	var offs []flatbuffers.UOffsetT
	for i, m := range entries {
		if m.Hidden != nil && *m.Hidden {
			continue
		}
		var label flatbuffers.UOffsetT
		if i < len(labels) {
			label = e.value(labels[i])
		}
		fbs.ChannelMenuEntryStart(b)
		if m.Plugin != "" {
			fbs.ChannelMenuEntryAddPlugin(b, createUUID(b, m.Plugin))
		} else if r := u.routes[m.Route]; r != nil && r.page != nil {
			fbs.ChannelMenuEntryAddPage(b, createUUID(b, r.page.doc.ID))
		}
		addOptional(b, label, fbs.ChannelMenuEntryAddLabel)
		offs = append(offs, fbs.ChannelMenuEntryEnd(b))
	}
	return offsetVector(b, offs)
}

// riskLimits writes the limits of the signed operations, in document order;
// 0 when there are none.
func riskLimits(b *flatbuffers.Builder, ls []schema.ChannelRiskLimit) flatbuffers.UOffsetT {
	if len(ls) == 0 {
		return 0
	}
	offs := make([]flatbuffers.UOffsetT, len(ls))
	for i, l := range ls {
		src, op, cur := b.CreateString(l.DataSource), b.CreateString(l.Operation), b.CreateString(l.Currency)
		amount := b.CreateString(l.MaxAmount)
		var sim flatbuffers.UOffsetT
		if l.MaxAmountUnverifiedSim != "" {
			sim = b.CreateString(l.MaxAmountUnverifiedSim)
		}
		fbs.ChannelRiskLimitStart(b)
		fbs.ChannelRiskLimitAddDataSource(b, src)
		fbs.ChannelRiskLimitAddOperation(b, op)
		fbs.ChannelRiskLimitAddCurrency(b, cur)
		fbs.ChannelRiskLimitAddMaxAmount(b, amount)
		addOptional(b, sim, fbs.ChannelRiskLimitAddMaxAmountUnverifiedSim)
		fbs.ChannelRiskLimitAddPerDay(b, clampU32(l.PerDay))
		fbs.ChannelRiskLimitAddInAppApproval(b, l.InAppApproval != nil && *l.InAppApproval)
		offs[i] = fbs.ChannelRiskLimitEnd(b)
	}
	return offsetVector(b, offs)
}

// smsTemplate is a checked template.
type smsTemplate struct {
	id     [16]byte
	key    string
	params []*param
	text   *value
}

// smsTemplateTables writes a plugin's templates, sorted by key; 0 when it
// declares none.
func smsTemplateTables(e *valueEnc, ts []*smsTemplate) flatbuffers.UOffsetT {
	if len(ts) == 0 {
		return 0
	}
	b := e.b
	offs := make([]flatbuffers.UOffsetT, len(ts))
	for i, t := range ts {
		params := e.params(t.params)
		text, key := e.value(t.text), b.CreateString(t.key)
		fbs.SmsTemplateStart(b)
		hi, lo := uuidHalves(t.id)
		fbs.SmsTemplateAddId(b, fbs.CreateUuid(b, hi, lo))
		fbs.SmsTemplateAddKey(b, key)
		fbs.SmsTemplateAddParams(b, params)
		addOptional(b, text, fbs.SmsTemplateAddText)
		offs[i] = fbs.SmsTemplateEnd(b)
	}
	return offsetVector(b, offs)
}
