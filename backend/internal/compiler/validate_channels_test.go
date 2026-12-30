// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"maps"
	"reflect"
	"slices"
	"testing"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// TestValidateProjectReportsBlockedElements_CHN_005 checks that the project's
// validation, which Studio's Problems tab reads, keeps the blocked elements a
// page holds: no validation of the page alone sees them.
// Verifies: CHN-005.
func TestValidateProjectReportsBlockedElements_CHN_005(t *testing.T) {
	t.Parallel()
	m := channelProject(t, true, true)
	edit(t, m, expPage, func(d map[string]any) {
		at(t, d, "root/slots/body/children/2")["channels"] = raw(t, `{}`)
		body := at(t, d, "root/slots")["body"].(map[string]any)
		body["children"] = append(body["children"].([]any), raw(t,
			`{"id":"01f0c450-6c00-7000-8000-000000000899","type":"BarcodeScanner"}`))
	})
	v, diags := NewValidator(m, Options{Limits: limits.Defaults(), ValidateOnly: true})
	if v == nil {
		t.Fatalf("diagnostics:\n%s", list(diags))
	}
	got := v.ValidateProject()
	for _, d := range got {
		if d.Code == plxerr.ChannelBlockedElement {
			return
		}
	}
	t.Fatalf("no %s in:\n%s", plxerr.ChannelBlockedElement, list(got))
}

// scanner is a widget that a text channel cannot show, with more fields.
func scanner(more string) string {
	return `{"id":"01f0c450-6c00-7000-8000-000000000899","type":"BarcodeScanner"` + more + `}`
}

// withNode returns the text of the home page of m with a node added to its
// body; m stays as it is.
func withNode(t *testing.T, m fstest.MapFS, node string) []byte {
	t.Helper()
	edited := maps.Clone(m)
	edit(t, edited, expPage, func(d map[string]any) {
		body := at(t, d, "root/slots/body")
		body["children"] = append(body["children"].([]any), raw(t, node))
	})
	return edited[expPage].Data
}

// rows lists the diagnostics as "code file#pointer".
func rows(ds plxerr.Diagnostics) []string {
	out := []string{}
	for _, d := range ds {
		out = append(out, d.Code.String()+" "+d.File+"#"+d.Path)
	}
	return out
}

// TestValidateChannels_CHN_005 checks the flows of a project on USSD with
// pages edited after loading: what an edit adds, what it resolves, and what
// the other pages and graphs still have.
// Verifies: CHN-005, STU-136.
func TestValidateChannels_CHN_005(t *testing.T) {
	t.Parallel()
	const (
		flow      = "plugins/shop/actions/locate.graph.json"
		added     = "PLX-2400 " + expPage + "#/root/slots/body/children/3"
		empty     = "PLX-2404 " + chExtra + "#/root"
		inGraph   = "PLX-2400 " + flow + "#/steps/0/action"
		runsFlow  = `"lifecycle":{"onEnter":{"steps":[{"id":"run","action":"callFlow","input":{"flow":"locate"}}]}}`
		extraHead = `{"id":"` + extraID + `","key":"extra","kind":"page","pageKind":"screen","schemaVersion":"1.0.0",
			"title":"Extra","route":"extra",`
		nothing = `"root":{"id":"01f0c450-6c00-7000-8000-000000000802","type":"Column"}}`
	)
	m := channelProject(t, true, true)
	m[flow] = &fstest.MapFile{Data: []byte(`{"id":"01f0c450-6c00-7000-8000-000000000898","key":"locate",
		"kind":"actionGraph","schemaVersion":"1.0.0","steps":[{"id":"a","action":"getLocation"}]}`)}
	edit(t, m, chPlugin, func(d map[string]any) {
		d["capabilities"] = raw(t, `{"messaging":["sms"],"deviceApis":["location"]}`)
	})
	// The second page shows nothing on USSD and calls a flow USSD cannot run;
	// the app's label is too long, which is no finding of a page or a graph.
	m[chExtra] = &fstest.MapFile{Data: []byte(extraHead + runsFlow + "," + nothing)}
	edit(t, m, chApp, func(d map[string]any) {
		d["channels"] = raw(t, `{"ussd":{"controls":{"more":"a label of more than twenty"}}}`)
	})
	v := newValidatorOf(t, m)
	project := v.ValidateProject()
	if got := rows(project); !slices.Contains(got, empty) || !slices.Contains(got, inGraph) {
		t.Errorf("the project's check lacks a finding of the channel:\n%s", list(project))
	}
	hidden := scanner(`,"channels":{"ussd":{"hide":true}}`)
	for _, c := range []struct {
		name  string
		pages map[string][]byte
		want  []string
	}{
		{"as loaded", nil, []string{inGraph, empty}},
		{"a blocked widget is added", map[string][]byte{expPage: withNode(t, m, scanner(""))}, []string{inGraph, empty, added}},
		{"the widget is hidden", map[string][]byte{expPage: withNode(t, m, hidden)}, []string{inGraph, empty}},
		{"the second page no longer calls the flow", map[string][]byte{chExtra: []byte(extraHead + nothing)}, []string{empty}},
		{
			"a page that does not parse keeps its loaded version",
			map[string][]byte{expPage: withNode(t, m, scanner("")), chExtra: []byte(`{"id":`)},
			[]string{inGraph, empty, added},
		},
		{"a file of no plugin is left out", map[string][]byte{"plugins/none/pages/home.page.json": m[expPage].Data}, []string{inGraph, empty}},
	} {
		if got := v.ValidateChannels(c.pages); !slices.Equal(rows(got), c.want) {
			t.Errorf("%s: %v, want %v", c.name, rows(got), c.want)
		}
	}
	if again := v.ValidateProject(); !reflect.DeepEqual(again, project) {
		t.Errorf("the loaded project changed:\n%s\nbefore:\n%s", list(again), list(project))
	}
}

// TestValidateChannelsWithoutAChannel_CHN_005 checks that a project on no
// text channel, or none at all, has nothing to report.
// Verifies: CHN-005.
func TestValidateChannelsWithoutAChannel_CHN_005(t *testing.T) {
	t.Parallel()
	m := channelProject(t, false, false)
	if got := newValidatorOf(t, m).ValidateChannels(map[string][]byte{expPage: withNode(t, m, scanner(""))}); got != nil {
		t.Errorf("a project without USSD reports:\n%s", list(got))
	}
	none, _ := NewValidator(fstest.MapFS{}, DefaultOptions())
	if got := none.ValidateChannels(nil); got != nil {
		t.Errorf("an empty project reports:\n%s", list(got))
	}
}

// TestValidateChannelsTime logs how long one call takes on the 50-page
// plugin of the budgets, put on USSD; the check runs in the background, so
// it has no budget.
func TestValidateChannelsTime(t *testing.T) {
	t.Parallel()
	m := manyPages(t, 100)
	edit(t, m, pluginFile, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{"enabled":true}}`) })
	edit(t, m, chApp, func(d map[string]any) { d["channels"] = raw(t, `{"ussd":{}}`) })
	v := newValidatorOf(t, m)
	v.ValidateChannels(nil) // the first run warms the caches
	start := time.Now()
	found := v.ValidateChannels(map[string][]byte{calculatorPage: m[calculatorPage].Data})
	t.Logf("50 pages of 100 nodes: %v, %d findings", time.Since(start), len(found))
}
