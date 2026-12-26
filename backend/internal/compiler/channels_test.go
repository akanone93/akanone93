// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"bytes"
	"slices"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

const (
	chPlugin = "plugins/shop/plugin.json"
	chApp    = "app.json"
	chExtra  = "plugins/shop/pages/extra.page.json"
	shopID   = "01f0c450-6c00-7000-8000-000000000709"
	homeID   = "01f0c450-6c00-7000-8000-00000000070a"
	extraID  = "01f0c450-6c00-7000-8000-000000000801"
)

// channelProject is the experiments project with a second page, a plugin
// enabled or not on the channel, and channel fields on a node, a step and
// that page. With fields false none of those fields is present.
func channelProject(t *testing.T, on, fields bool) fstest.MapFS {
	t.Helper()
	m := experimentsProject(t)
	m[chExtra] = &fstest.MapFile{Data: []byte(`{"id":"` + extraID + `","key":"extra","kind":"page","pageKind":"screen",
		"schemaVersion":"1.0.0","title":"Extra","route":"extra",
		"root":{"id":"01f0c450-6c00-7000-8000-000000000802","type":"Text","props":{"data":"x"}}}`)}
	edit(t, m, chPlugin, func(d map[string]any) {
		d["pages"] = []any{homeID, extraID}
		d["capabilities"] = raw(t, `{"messaging":["sms"]}`)
		d["smsTemplates"] = raw(t, `[{"id":"01f0c450-6c00-7000-8000-000000000803","key":"receipt",
			"params":[{"id":"01f0c450-6c00-7000-8000-000000000804","name":"code","type":"string","required":true}],
			"text":{"$expr":"\"Code \" + params.code"}}]`)
		if fields {
			d["channels"] = map[string]any{"ussd": map[string]any{"enabled": on, "label": "Shop menu"}}
		}
	})
	if fields && on {
		edit(t, m, chApp, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{}}`) })
	}
	edit(t, m, expPage, func(d map[string]any) {
		d["lifecycle"] = raw(t, `{"onEnter":{"steps":[{"id":"send","action":"sendSms",
			"input":{"template":"receipt","params":{"code":"1"}}}]}}`)
		text := at(t, d, "root/slots/body/children/1")
		if fields {
			text["channels"] = raw(t, `{"ussd":{"label":"Short","text":"Plain",
				"alternative":{"id":"01f0c450-6c00-7000-8000-000000000805","type":"Text","props":{"data":"Menu"}}}}`)
			at(t, d, "root/slots/body/children/2")["channels"] = raw(t, `{"ussd":{"hide":true}}`)
		}
	})
	return m
}

func compileOK(t *testing.T, m fstest.MapFS) *Result {
	t.Helper()
	res := compileFS(m)
	if res.Diagnostics.HasErrors() || res.App == nil {
		t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
	}
	return res
}

func homePage(t *testing.T, b *bundle.Bundle) *fbs.Page {
	t.Helper()
	for _, s := range b.Sections {
		if s.Kind == bundle.SectionPage {
			if pg := fbs.GetRootAsPage(s.Data, 0); string(pg.Strings(int(pg.Key()))) == "home" {
				return pg
			}
		}
	}
	t.Fatal("no home page")
	return nil
}

// TestChannelFieldsOfAPluginOffTheChannel_CHN_007 checks that a plugin that
// is off the channel compiles to the same bytes with and without channel
// fields.
// Verifies: CHN-007, CMP-002.
func TestChannelFieldsOfAPluginOffTheChannel_CHN_007(t *testing.T) {
	t.Parallel()
	with, without := compileOK(t, channelProject(t, false, true)), compileOK(t, channelProject(t, false, false))
	if !bytes.Equal(with.App.Data, without.App.Data) || !bytes.Equal(with.Plugins[0].Data, without.Plugins[0].Data) {
		t.Error("channel fields of a plugin off the channel changed the bundles")
	}
}

// TestChannelSettingsAreCompiled_CHN_006 reads back the node, plugin,
// template and feature data a plugin on the channel writes.
// Verifies: CHN-006.
func TestChannelSettingsAreCompiled_CHN_006(t *testing.T) {
	t.Parallel()
	m := channelProject(t, true, true)
	res := compileOK(t, m)
	read := readAll(t, res)
	meta := metaOf(t, read[1])
	var ch fbs.ChannelSettings
	if meta.ChannelsLength() != 1 || !meta.Channels(&ch, 0) || ch.Label(nil) == nil {
		t.Fatalf("channels = %d", meta.ChannelsLength())
	}
	var features []string
	for i := range ch.FeaturesLength() {
		features = append(features, string(ch.Features(i)))
	}
	if want := []string{textAlternative, textBase}; !slices.Equal(features, want) {
		t.Errorf("features = %v, want %v", features, want)
	}
	if meta.SmsTemplatesLength() != 1 || meta.Capabilities(nil).MessagingLength() != 1 {
		t.Errorf("templates = %d, messaging = %d", meta.SmsTemplatesLength(), meta.Capabilities(nil).MessagingLength())
	}
	if !slices.Contains(res.Plugins[0].Features, messagingSMSFeature+".v1") {
		t.Errorf("features = %v, want messaging", res.Plugins[0].Features)
	}

	pg := homePage(t, read[1])
	children := map[uint32]bool{}
	var alternative uint32
	var hidden bool
	var n fbs.Node
	for i := range pg.NodesLength() {
		pg.Nodes(&n, i)
		for j := range n.ChildrenLength() {
			children[n.Children(j)] = true
		}
		var nc fbs.NodeChannel
		if n.ChannelsLength() == 1 && n.Channels(&nc, 0) {
			hidden = hidden || nc.Hide()
			if a := nc.Alternative(); a != 0 {
				alternative = a
				if nc.Label(nil) == nil || nc.Text(nil) == nil {
					t.Error("label or text is missing")
				}
			}
		}
	}
	if !hidden || alternative == 0 || children[alternative] || !pg.Nodes(&n, int(alternative)) {
		t.Errorf("hidden = %v, alternative = %d, listed as a child = %v", hidden, alternative, children[alternative])
	}
	again := compileOK(t, m)
	if !bytes.Equal(again.App.Data, res.App.Data) || !bytes.Equal(again.Plugins[0].Data, res.Plugins[0].Data) {
		t.Error("two compilations differ (CMP-002)")
	}
}

// TestChannelStepPageAndAppSettings_CHN_007 reads back a step alternative
// with its redaction, a page of the channel only, the home menu and the risk
// limits.
// Verifies: CHN-007.
func TestChannelStepPageAndAppSettings_CHN_007(t *testing.T) {
	t.Parallel()
	m := channelProject(t, true, true)
	edit(t, m, chExtra, func(d map[string]any) {
		d["channels"] = raw(t, `{"ussd":{"only":true,"title":"Only here"}}`)
	})
	edit(t, m, expPage, func(d map[string]any) {
		d["state"] = raw(t, `[{"id":"01f0c450-6c00-7000-8000-000000000806","name":"friend","type":"string","default":"","sensitive":true}]`)
		step := at(t, d, "lifecycle/onEnter/steps/0")
		step["channels"] = raw(t, `{"ussd":{"alternative":{"action":"sendSms",
			"input":{"template":"receipt","to":{"$expr":"page.friend"},"params":{"code":"2"}}}}}`)
	})
	edit(t, m, chPlugin, func(d map[string]any) {
		d["capabilities"] = raw(t, `{"messaging":["sms","sms.anyRecipient"],"networkDomains":["api.example.com"]}`)
		d["dataSources"] = raw(t, `[{"id":"01f0c450-6c00-7000-8000-000000000807","name":"api","kind":"rest","type":"list<string>","mock":[],
			"config":{"baseUrl":"apiBaseUrl","path":"/items","operations":{"pay":{"method":"POST","path":"/pay"}}}}]`)
	})
	edit(t, m, chApp, func(d map[string]any) {
		d["capabilities"] = raw(t, `{"networkDomains":["api.example.com"]}`)
		d["variables"] = raw(t, `[{"name":"apiBaseUrl","type":"string"}]`)
		d["environments"] = raw(t, `[{"key":"production","name":"Production","values":{"apiBaseUrl":"https://api.example.com"}}]`)
		d["channels"] = raw(t, `{"ussd":{"flutter":false,"title":"Menu","userData":"plux","slowCall":"sms",
			"homeMenu":[{"plugin":"`+shopID+`"},{"route":"extra","label":"More"},{"route":"home","hidden":true}],
			"riskLimits":[{"dataSource":"api","operation":"pay","currency":"EUR","maxAmount":"20.50","perDay":3}]}}`)
	})
	res := compileOK(t, m)
	read := readAll(t, res)

	var ch fbs.ChannelSettings
	app := metaOf(t, read[0])
	if !app.Channels(&ch, 0) || !ch.TextOnly() || ch.HomeMenuLength() != 2 || ch.RiskLimitsLength() != 1 ||
		ch.UserData() != fbs.UserDataModePlux || ch.SlowCall() != fbs.SlowCallPolicySms {
		t.Errorf("app settings: textOnly %v, menu %d, limits %d", ch.TextOnly(), ch.HomeMenuLength(), ch.RiskLimitsLength())
	}
	meta := metaOf(t, read[1])
	if !meta.Channels(&ch, 0) || meta.PagesLength() != 1 || ch.PagesLength() != 1 {
		t.Errorf("device pages %d, channel pages %d, want 1 and 1", meta.PagesLength(), ch.PagesLength())
	}
	var found bool
	for _, s := range read[1].Sections {
		if s.Kind != bundle.SectionActions {
			continue
		}
		a := fbs.GetRootAsActions(s.Data, 0)
		var g fbs.Graph
		var st fbs.Step
		var sc fbs.StepChannel
		for i := range a.GraphsLength() {
			a.Graphs(&g, i)
			for j := range g.StepsLength() {
				g.Steps(&st, j)
				if st.Channels(&sc, 0) {
					found = sc.Action() != 0 && sc.InputLength() == 3 && sc.RedactLength() == 1 && st.RedactLength() == 0
				}
			}
		}
	}
	if !found {
		t.Error("the step alternative or its redaction is missing")
	}
}

// Verifies: CHN-027, SCH-012.
// An SMS stays readable with operators and on phones, so its parameters read
// no sensitive value, on the device and in the step's alternative on USSD.
func TestSensitiveSMS_CHN_027(t *testing.T) {
	t.Parallel()
	const step = "/lifecycle/onEnter/steps/0"
	code := func(expr string) any {
		return map[string]any{"template": "receipt", "params": map[string]any{"code": map[string]any{"$expr": expr}}}
	}
	for _, tc := range []struct {
		name, expr string
		ussd       bool
	}{
		{name: "page state", expr: "page.pin"},
		{name: "a part of a text", expr: `"PIN " + page.pin`},
		{name: "user context", expr: `user.fullName ?? ""`},
		{name: "the alternative on USSD", expr: "page.pin", ussd: true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			m := channelProject(t, true, true)
			edit(t, m, chApp, func(d map[string]any) {
				d["userContext"] = append(d["userContext"].([]any), raw(t, `{"name":"fullName","type":"string","sensitive":true}`))
			})
			edit(t, m, expPage, func(d map[string]any) {
				d["state"] = raw(t, `[{"id":"01f0c450-6c00-7000-8000-000000000806","name":"pin","type":"string","default":"","sensitive":true},
					{"id":"01f0c450-6c00-7000-8000-000000000809","name":"shown","type":"string","default":""}]`)
				at(t, d, strings.TrimPrefix(step, "/"))["input"] = code("page.shown")
			})
			compileOK(t, m)
			ptr := step + "/input/params"
			edit(t, m, expPage, func(d map[string]any) {
				if !tc.ussd {
					at(t, d, strings.TrimPrefix(step, "/"))["input"] = code(tc.expr)
					return
				}
				ptr = step + "/channels/ussd/alternative/input/params"
				at(t, d, strings.TrimPrefix(step, "/"))["channels"] = map[string]any{
					"ussd": map[string]any{"alternative": map[string]any{"action": "sendSms", "input": code(tc.expr)}},
				}
			})
			wantDiag(t, compileFS(m), plxerr.SMSTemplateInvalid, expPage, ptr)
		})
	}
}

// TestChannelErrors_CHN_032 reports each channel error where it stands.
// Verifies: CHN-032, CHN-007.
func TestChannelErrors_CHN_032(t *testing.T) {
	t.Parallel()
	only := func(d map[string]any) { d["channels"] = map[string]any{"ussd": map[string]any{"only": true}} }
	for _, tc := range []struct {
		name, file, ptr string
		code            plxerr.Code
		change          func(t *testing.T, m fstest.MapFS)
	}{
		{"nested alternative", expPage, "/root", plxerr.ChannelAlternativeInvalid, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, expPage, func(d map[string]any) {
				alt := at(t, d, "root/slots/body/children/1/channels/ussd/alternative")
				alt["channels"] = raw(t, `{"ussd":{"alternative":{"id":"01f0c450-6c00-7000-8000-000000000808","type":"Text","props":{"data":"y"}}}}`)
			})
		}},
		{"unknown step action", expPage, "/lifecycle", plxerr.ChannelAlternativeInvalid, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, expPage, func(d map[string]any) {
				at(t, d, "lifecycle/onEnter/steps/0")["channels"] = raw(t, `{"ussd":{"alternative":{"action":"nothing"}}}`)
			})
		}},
		{"only and excluded", chExtra, "/channels/ussd", plxerr.ChannelPageInvalid, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, chExtra, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{"only":true,"exclude":true}}`) })
		}},
		{"only as entry route", chApp, "/entryRoute", plxerr.ChannelPageInvalid, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, chExtra, only)
			edit(t, m, chApp, func(d map[string]any) { d["entryRoute"] = "extra" })
		}},
		{"menu of an unknown route", chApp, "/channels/ussd/homeMenu/0", plxerr.ChannelPageInvalid, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, chApp, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{"homeMenu":[{"route":"nowhere"}]}}`) })
		}},
		{"undeclared parameter", chPlugin, "/smsTemplates/0/text", plxerr.SMSTemplateInvalid, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, chPlugin, func(d map[string]any) {
				d["smsTemplates"].([]any)[0].(map[string]any)["text"] = raw(t, `{"$expr":"params.other"}`)
			})
		}},
		{"params of the wrong name", expPage, "/lifecycle", plxerr.SMSTemplateInvalid, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, expPage, func(d map[string]any) {
				at(t, d, "lifecycle/onEnter/steps/0/input")["params"] = raw(t, `{"nope":"1"}`)
			})
		}},
		{"missing capability", expPage, "/lifecycle", plxerr.DeviceCapabilityUndeclared, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, expPage, func(d map[string]any) { at(t, d, "lifecycle/onEnter/steps/0/input")["to"] = "+4915100000000" })
		}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			m := channelProject(t, true, true)
			tc.change(t, m)
			wantDiag(t, compileFS(m), tc.code, tc.file, tc.ptr)
		})
	}
}
