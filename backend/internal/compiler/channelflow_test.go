// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"bytes"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

const thirdID = "01f0c450-6c00-7000-8000-000000000901"

// flowPage adds a page to the shop plugin of a channel project.
func flowPage(t *testing.T, m fstest.MapFS, key, id, root, extra string) {
	t.Helper()
	m["plugins/shop/pages/"+key+".page.json"] = &fstest.MapFile{Data: []byte(`{"id":"` + id + `","key":"` + key + `","kind":"page",
		"pageKind":"screen","schemaVersion":"1.0.0","title":"T","route":"` + key + `",` + extra + `"root":` + root + `}`)}
	edit(t, m, chPlugin, func(d map[string]any) { d["pages"] = append(d["pages"].([]any), id) })
}

// flowProject is the channel project, plugin on the channel.
func flowProject(t *testing.T) fstest.MapFS {
	t.Helper()
	return channelProject(t, true, true)
}

// bodyNodes replaces the home page's body with the given nodes.
func bodyNodes(t *testing.T, m fstest.MapFS, nodes string) {
	t.Helper()
	edit(t, m, expPage, func(d map[string]any) {
		at(t, d, "root/slots")["body"] = raw(t, `{"id":"01f0c450-6c00-7000-8000-000000000910","type":"Column","children":[`+nodes+`]}`)
		delete(d, "lifecycle")
	})
}

func slider(n string, extra string) string {
	return `{"id":"01f0c450-6c00-7000-8000-0000000009` + n + `","type":"RangeSlider","props":{"values":{"start":0.2,"end":0.8}}` + extra + `}`
}

func diagsWith(res *Result, code plxerr.Code) []plxerr.Diagnostic {
	var out []plxerr.Diagnostic
	for _, d := range res.Diagnostics {
		if d.Code == code {
			out = append(out, d)
		}
	}
	return out
}

// TestChannelRules_CHN_005 checks each rule of what a channel cannot run.
// Verifies: CHN-005, CHN-008, CHN-015.
func TestChannelRules_CHN_005(t *testing.T) {
	t.Parallel()
	button := `{"id":"01f0c450-6c00-7000-8000-000000000920","type":"FilledButton","props":{},
		"slots":{"child":{"id":"01f0c450-6c00-7000-8000-000000000921","type":"Text","props":{"data":"Go"}}},
		"events":{"onPressed":{"steps":STEPS}}}`
	steps := func(s string) string { return strings.Replace(button, "STEPS", s, 1) }
	cases := []struct {
		name  string
		code  plxerr.Code
		want  int
		setup func(t *testing.T, m fstest.MapFS)
	}{
		{"blocked widget", plxerr.ChannelBlockedElement, 1, func(t *testing.T, m fstest.MapFS) { bodyNodes(t, m, slider("30", "")) }},
		{"hidden", plxerr.ChannelBlockedElement, 0, func(t *testing.T, m fstest.MapFS) {
			bodyNodes(t, m, slider("30", `,"channels":{"ussd":{"hide":true}}`))
		}},
		{"hidden parent", plxerr.ChannelBlockedElement, 0, func(t *testing.T, m fstest.MapFS) {
			bodyNodes(t, m, `{"id":"01f0c450-6c00-7000-8000-000000000931","type":"Column","channels":{"ussd":{"hide":true}},
				"children":[`+slider("30", "")+`]}`)
		}},
		{"alternative", plxerr.ChannelBlockedElement, 0, func(t *testing.T, m fstest.MapFS) {
			bodyNodes(t, m, slider("30", `,"channels":{"ussd":{"alternative":
				{"id":"01f0c450-6c00-7000-8000-000000000932","type":"Text","props":{"data":"x"}}}}`))
		}},
		{"blocked action on the error branch", plxerr.ChannelBlockedElement, 1, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, chPlugin, func(d map[string]any) {
				d["capabilities"] = raw(t, `{"messaging":["sms"],"deviceApis":["location"]}`)
			})
			bodyNodes(t, m, steps(`[{"id":"a","action":"delay","input":{"duration":1},"onError":"b"},
				{"id":"b","action":"getLocation"}]`))
		}},
		{"information for an excluded page", plxerr.ChannelPageInvalid, 1, func(t *testing.T, m fstest.MapFS) {
			flowPage(t, m, "away", thirdID, `{"id":"01f0c450-6c00-7000-8000-000000000933","type":"Text","props":{"data":"x"}}`,
				`"channels":{"ussd":{"exclude":true}},`)
			bodyNodes(t, m, steps(`[{"id":"a","action":"navigate","input":{"route":"away"}}]`))
		}},
		{"page with nothing to show", plxerr.ChannelPageInvalid, 1, func(t *testing.T, m fstest.MapFS) {
			flowPage(t, m, "empty", thirdID, `{"id":"01f0c450-6c00-7000-8000-000000000933","type":"Column"}`, "")
		}},
		{"storage without a store", plxerr.ChannelStoreModeMissing, 1, func(t *testing.T, m fstest.MapFS) {
			bodyNodes(t, m, steps(`[{"id":"a","action":"kvSet","input":{"key":"k","value":"v"}}]`))
		}},
		{"long label", plxerr.ChannelLabelTooLong, 1, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, chApp, func(d map[string]any) {
				d["channels"] = raw(t, `{"ussd":{"controls":{"more":"`+strings.Repeat("m", 21)+`"}}}`)
			})
		}},
		{"label outside GSM-7", plxerr.ChannelLabelTooLong, 1, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, chPlugin, func(d map[string]any) {
				at(t, d, "channels/ussd")["label"] = strings.Repeat("ж", 78)
			})
		}},
		{"app not on the channel", plxerr.ChannelNotPublishable, 1, func(t *testing.T, m fstest.MapFS) {
			edit(t, m, chApp, func(d map[string]any) { delete(d, "channels") })
		}},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			m := flowProject(t)
			c.setup(t, m)
			res := compileFS(m)
			if got := diagsWith(res, c.code); len(got) != c.want {
				t.Errorf("%s = %d, want %d:\n%s", c.code, len(got), c.want, list(res.Diagnostics))
			}
		})
	}
}

// TestChannelReachability_CHN_005 walks a project with a component used
// twice, a sheet, a cycle and a development build.
// Verifies: CHN-005, CHN-008, CMP-002.
func TestChannelReachability_CHN_005(t *testing.T) {
	t.Parallel()
	m := flowProject(t)
	flowPage(t, m, "sheet", thirdID, `{"id":"01f0c450-6c00-7000-8000-000000000940","type":"Column","children":[`+
		slider("41", "")+`,{"id":"01f0c450-6c00-7000-8000-000000000942","type":"FilledButton",
		"slots":{"child":{"id":"01f0c450-6c00-7000-8000-000000000943","type":"Text","props":{"data":"Home"}}},
		"events":{"onPressed":{"steps":[{"id":"back","action":"navigate","input":{"route":"home"}}]}}}]}`, "")
	bodyNodes(t, m, `{"id":"01f0c450-6c00-7000-8000-000000000944","type":"FilledButton",
		"slots":{"child":{"id":"01f0c450-6c00-7000-8000-000000000945","type":"Text","props":{"data":"Open"}}},
		"events":{"onPressed":{"steps":[{"id":"open","action":"openBottomSheet","input":{"route":"sheet"}}]}}}`)
	opts := DefaultOptions()
	release := Compile(m, opts)
	got := diagsWith(release, plxerr.ChannelBlockedElement)
	if len(got) != 1 || got[0].Severity != plxerr.SeverityError || !strings.Contains(got[0].Message, " → sheet") {
		t.Fatalf("diagnostics:\n%s", list(release.Diagnostics))
	}
	if len(release.Channels) != 1 {
		t.Fatalf("channels = %+v", release.Channels)
	}
	r := release.Channels[0]
	if r.Channel != "ussd" || r.Plugin != "shop" || !slices.Contains(r.Pages, "sheet") || len(r.Blocked) != 1 ||
		!slices.Equal(r.Blocked[0].Flow, []string{"home", "sheet"}) || r.Blocked[0].Element != "RangeSlider" {
		t.Errorf("report = %+v", r)
	}
	if again := Compile(m, opts); !reflect.DeepEqual(again.Channels, release.Channels) {
		t.Error("two runs give different reports")
	}
	opts.Mode = Development
	dev := Compile(m, opts)
	if got := diagsWith(dev, plxerr.ChannelBlockedElement); len(got) != 1 || got[0].Severity != plxerr.SeverityWarning || dev.App == nil {
		t.Errorf("development diagnostics:\n%s", list(dev.Diagnostics))
	}
}

// TestAlternativeOfAPluginOffTheChannelAddsNothing_CHN_007 checks that a
// subtree the bundle does not carry raises no feature and ships no icon.
// Verifies: CHN-007, CMP-002.
func TestAlternativeOfAPluginOffTheChannelAddsNothing_CHN_007(t *testing.T) {
	t.Parallel()
	build := func(alternative bool) *Result {
		m := channelProject(t, false, false)
		if alternative {
			edit(t, m, expPage, func(d map[string]any) {
				at(t, d, "root/slots/body/children/1")["channels"] = raw(t, `{"ussd":{"alternative":
					{"id":"01f0c450-6c00-7000-8000-000000000950","type":"Column","children":[
					{"id":"01f0c450-6c00-7000-8000-000000000951","type":"Icon","props":{"icon":{"name":"home"}}},
					{"id":"01f0c450-6c00-7000-8000-000000000952","type":"FilledButton",
					"events":{"onPressed":{"steps":[{"id":"a","action":"kvSet","input":{"key":"k","value":"v"},
					"retry":{"count":2}}]}}}]}}}`)
			})
		}
		opts := DefaultOptions()
		opts.IconFont = func(set icons.Set, names []string) ([]byte, error) {
			return []byte(string(set) + strings.Join(names, ",")), nil
		}
		res := Compile(m, opts)
		if res.Diagnostics.HasErrors() || res.App == nil {
			t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
		}
		return res
	}
	with, without := build(true), build(false)
	if !slices.Equal(with.Plugins[0].Features, without.Plugins[0].Features) {
		t.Errorf("features = %v, want %v", with.Plugins[0].Features, without.Plugins[0].Features)
	}
	if !bytes.Equal(with.App.Data, without.App.Data) || !bytes.Equal(with.Plugins[0].Data, without.Plugins[0].Data) {
		t.Error("an alternative of a plugin off the channel changed the bundles")
	}
}

// TestChannelHiddenRequiredInput_CHN_005 hides the input of a required field
// of a form that is submitted on the channel.
// Verifies: CHN-005.
func TestChannelHiddenRequiredInput_CHN_005(t *testing.T) {
	t.Parallel()
	m := project(t, formsDir)
	edit(t, m, formsPl, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{"enabled":true}}`) })
	edit(t, m, formsApp, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{}}`) })
	hidden := 0
	edit(t, m, formsPage, func(d map[string]any) {
		var walk func(v any)
		walk = func(v any) {
			switch x := v.(type) {
			case []any:
				for _, c := range x {
					walk(c)
				}
			case map[string]any:
				if x["testId"] == "email" {
					x["channels"] = raw(t, `{"ussd":{"hide":true}}`)
					hidden++
				}
				for _, c := range x {
					walk(c)
				}
			}
		}
		walk(d)
	})
	res := compileFS(m)
	got := slices.DeleteFunc(diagsWith(res, plxerr.ChannelPageInvalid), func(d plxerr.Diagnostic) bool {
		return !strings.Contains(d.Message, `"email"`)
	})
	if hidden != 1 || len(got) != 1 {
		t.Errorf("hidden = %d, diagnostics:\n%s", hidden, list(res.Diagnostics))
	}
}

// TestChannelSensitiveFields_USSD_021 submits a form with one and with two
// sensitive fields: the channel cannot keep the first until the second is
// typed.
// Verifies: USSD-021.
func TestChannelSensitiveFields_USSD_021(t *testing.T) {
	t.Parallel()
	for _, fields := range [][]string{{"email"}, {"email", "confirm"}} {
		m := project(t, formsDir)
		edit(t, m, formsPl, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{"enabled":true}}`) })
		edit(t, m, formsApp, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{}}`) })
		edit(t, m, formsPage, func(d map[string]any) {
			for _, name := range fields {
				field := slices.IndexFunc(at(t, d, "forms/0")["fields"].([]any), func(f any) bool { return f.(map[string]any)["name"] == name })
				at(t, d, "forms/0/fields/"+strconv.Itoa(field))["sensitive"] = true
			}
		})
		res := compileFS(m)
		got := slices.DeleteFunc(diagsWith(res, plxerr.ChannelPageInvalid), func(d plxerr.Diagnostic) bool {
			return !strings.Contains(d.Message, "sensitive values")
		})
		if len(got) != len(fields)-1 {
			t.Errorf("%v: diagnostics:\n%s", fields, list(res.Diagnostics))
		}
	}
}

// TestChannelSharedElementsAreReportedOnce_CHN_005 uses a component twice
// and navigates to a page of another plugin and back.
// Verifies: CHN-005, CMP-002.
func TestChannelSharedElementsAreReportedOnce_CHN_005(t *testing.T) {
	t.Parallel()
	m := flowProject(t)
	const comp = "01f0c450-6c00-7000-8000-000000000960"
	m["components/range.component.json"] = &fstest.MapFile{Data: []byte(`{"id":"` + comp + `","key":"range",
		"kind":"component","schemaVersion":"1.0.0","name":"Range","version":1,"root":` + slider("61", "") + `}`)}
	use := func(n string) string {
		return `{"id":"01f0c450-6c00-7000-8000-0000000009` + n + `","component":{"id":"` + comp + `","version":1}}`
	}
	open := func(n, route string) string {
		return `{"id":"01f0c450-6c00-7000-8000-0000000009` + n + `","type":"FilledButton",
			"slots":{"child":{"id":"01f0c450-6c00-7000-8000-000000000a` + n + `","type":"Text","props":{"data":"Go"}}},
			"events":{"onPressed":{"steps":[{"id":"go","action":"navigate","input":{"route":"` + route + `"}}]}}}`
	}
	bodyNodes(t, m, use("62")+","+use("63")+","+open("64", "far"))
	const farPlugin, farPage = "01f0c450-6c00-7000-8000-000000000970", "01f0c450-6c00-7000-8000-000000000971"
	m["plugins/far/plugin.json"] = &fstest.MapFile{Data: []byte(`{"id":"` + farPlugin + `","key":"far","kind":"plugin",
		"name":"Far","team":"experiments","schemaVersion":"1.0.0","entryPage":"` + farPage + `","pages":["` + farPage + `"],
		"icon":{"monogram":{"background":"#0B6E4F","text":"F"}},"channels":{"ussd":{"enabled":true}}}`)}
	m["plugins/far/pages/far.page.json"] = &fstest.MapFile{Data: []byte(`{"id":"` + farPage + `","key":"far","kind":"page",
		"pageKind":"screen","schemaVersion":"1.0.0","title":"Far","route":"far","root":` + open("65", "home") + `}`)}
	edit(t, m, chApp, func(d map[string]any) { d["plugins"] = []any{"shop", "far"} })
	res := compileFS(m)
	got := diagsWith(res, plxerr.ChannelBlockedElement)
	if len(got) != 1 || len(res.Channels) != 2 || !slices.Contains(res.Channels[0].Pages, "far") {
		t.Errorf("channels = %+v, diagnostics:\n%s", res.Channels, list(res.Diagnostics))
	}
}
