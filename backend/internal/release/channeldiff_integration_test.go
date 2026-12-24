// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"context"
	"encoding/json"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

// putOnUSSD enables the channel for the loan calculator, whose first page
// then has to open without a parameter or an attested device.
func (f *fixture) putOnUSSD(t *testing.T) {
	t.Helper()
	ctx := context.Background()
	for _, c := range []struct {
		plugin, path string
		change       func(map[string]any)
	}{
		{"", "app.json", func(d map[string]any) { d["channels"] = map[string]any{"ussd": map[string]any{"title": "Loans"}} }},
		{f.loans, "plugins/loans/plugin.json", func(d map[string]any) { d["channels"] = map[string]any{"ussd": map[string]any{"enabled": true}} }},
		{f.loans, "plugins/loans/pages/calculator.page.json", func(d map[string]any) {
			param := d["params"].([]any)[0].(map[string]any)
			delete(param, "required")
			param["default"] = "personal-loan"
			delete(d["security"].(map[string]any), "requiresAssurance")
		}},
	} {
		if _, _, err := f.docs.AcquireLock(ctx, f.owner, f.app, c.plugin, "edit", false); err != nil {
			t.Fatal(err)
		}
		was, err := f.docs.GetDocument(ctx, f.owner, f.app, c.plugin, c.path)
		if err != nil {
			t.Fatal(err)
		}
		var doc map[string]any
		if err := json.Unmarshal(was.Content, &doc); err != nil {
			t.Fatal(err)
		}
		c.change(doc)
		content, err := json.Marshal(doc)
		if err != nil {
			t.Fatal(err)
		}
		if _, err := f.docs.PutDocument(ctx, f.owner, f.app, c.plugin, "edit", c.path, content, was.Revision); err != nil {
			t.Fatal(err)
		}
	}
}

// Verifies: CHN-029, STU-149.
// The approval of a promotion shows the screens a person reaches on USSD in
// the release the channel holds beside those of the new one, with what
// changed. An app that is on no text channel has no such report.
func TestApprovalShowsTheChannelsScreens_CHN_029(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	g := newGuarded(t, settings.Standard)
	reviewer, prod := g.reviewer(t, "r@example.com"), g.envs["production"].ID
	ask := func(sequence int64) (request string, screens []simulator.ChannelDiff) {
		t.Helper()
		_, err := g.rel.PromoteRelease(ctx, g.owner, g.app, sequence, prod, "")
		request = requestNamed(t, err)
		review, err := g.engine.Review(ctx, g.viewer, g.app, request)
		if err != nil {
			t.Fatal(err)
		}
		for _, r := range review.Evidence.Reports {
			if r.Kind != "channels" {
				continue
			}
			if err := json.Unmarshal(r.Content, &screens); err != nil {
				t.Fatal(err)
			}
		}
		return request, screens
	}
	if _, screens := ask(g.releaseOfDevelopment(t).Sequence); screens != nil {
		t.Errorf("an app without a text channel has the screens %+v", screens)
	}

	g.putOnUSSD(t)
	g.publish(t, "", false)
	g.publish(t, g.loans, false)
	first := g.makeRelease(t, "development", map[string]int64{"": 2, "loans": 2})
	request, screens := ask(first.Sequence)
	if len(screens) != 1 || screens[0].Channel != "ussd" || screens[0].Problem != "" || len(screens[0].Pages) < 3 {
		t.Fatalf("the first release on the channel: %+v", screens)
	}
	for _, p := range screens[0].Pages {
		if p.Change != simulator.ChangeAdded {
			t.Errorf("%s/%s is %s in the first release", p.Plugin, p.Page, p.Change)
		}
	}
	if _, err := g.engine.Decide(ctx, reviewer, g.app, request, approval.DecisionApprove, "read"); err != nil {
		t.Fatal(err)
	}
	if _, err := g.rel.PromoteRelease(ctx, g.owner, g.app, first.Sequence, prod, ""); err != nil {
		t.Fatal(err)
	}

	g.editText(t, "Your new schedule")
	next := g.makeRelease(t, "development", map[string]int64{"": 3, "loans": 3})
	_, screens = ask(next.Sequence)
	changed := map[string]simulator.PageDiff{}
	for _, p := range screens[0].Pages {
		if p.Change != simulator.ChangeNone {
			changed[p.Plugin+"/"+p.Page] = p
		}
	}
	result := changed["loans/result"]
	if len(changed) != 1 || result.Change != simulator.ChangeChanged ||
		!strings.Contains(result.Before[0].Text, "Your schedule") || !strings.Contains(result.After[0].Text, "Your new schedule") || !result.After[0].Changed {
		t.Errorf("changed pages: %+v", changed)
	}
}
