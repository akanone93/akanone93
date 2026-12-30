// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// lower has the api role say what the app has lowered, and the runtime ask.
func (g *rig) lower(values map[string]int64) {
	g.t.Helper()
	g.api.set(func() { g.api.lowered = values })
	if err := g.client.Check(context.Background()); err != nil {
		g.t.Fatal(err)
	}
}

// Verifies: LIM-002.
// An app has the lower values the api role sends, from the next list on. A
// value that would raise a limit, that the registry does not allow or that
// belongs to a limit this version does not know changes nothing, and neither
// does it stand in the way of the others.
func TestLimitsOfAnApp_LIM_002(t *testing.T) {
	t.Parallel()
	installation, err := limits.Defaults().Tighten(limits.UssdScreensPerSession, limits.ScopeInstallation, 40)
	if err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		name string
		send map[string]int64
		want map[limits.Key]int64
	}{
		{name: "nothing is lowered"},
		{
			name: "an app and an organisation lowered something",
			send: map[string]int64{"ussd.screensPerSession": 5, "ussd.adaptersPerOrganization": 2},
			want: map[limits.Key]int64{limits.UssdScreensPerSession: 5, limits.UssdAdaptersPerOrganization: 2},
		},
		{
			name: "a raise, also below the registry's default",
			send: map[string]int64{"ussd.screensPerSession": 50, "ussd.sessionLifetime": 600_000, "ussd.menuItemsPerScreen": 4},
			want: map[limits.Key]int64{limits.UssdMenuItemsPerScreen: 4},
		},
		{
			name: "values and scopes the registry does not allow",
			send: map[string]int64{"ussd.sessionLifetime": 0, "ussd.screenCharsGsm": -1, "ussd.releasesCached": 1, "ussd.menuItemsPerScreen": 4},
			want: map[limits.Key]int64{limits.UssdMenuItemsPerScreen: 4},
		},
		{
			name: "the size of a bundle, which is checked when a release is made",
			send: map[string]int64{"bundle.pageSectionSize": 1, "ussd.menuItemsPerScreen": 4},
			want: map[limits.Key]int64{limits.UssdMenuItemsPerScreen: 4},
		},
		{
			name: "a limit of a newer version",
			send: map[string]int64{"ussd.notYetKnown": 1, "ussd.menuItemsPerScreen": 4},
			want: map[limits.Key]int64{limits.UssdMenuItemsPerScreen: 4},
		},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			g := newRig(t)
			client, err := NewClient(ClientOptions{HTTP: g.api.client, BaseURL: g.api.url, RuntimeID: testRuntime, Prover: prover{}, Limits: installation, Now: g.clock.now})
			if err != nil {
				t.Fatal(err)
			}
			g.start(func(o *Options) { o.Client = client })
			g.client = client
			if n := g.releases.Limits(testOrg, testApp, testEnv).Get(limits.UssdScreensPerSession); n != 40 {
				t.Errorf("before the first list the limit is %d, want the installation's", n)
			}
			g.lower(tc.send)
			got, other := g.releases.Limits(testOrg, testApp, testEnv), g.releases.Limits(testOrg, "another app", testEnv)
			for _, d := range limits.Definitions() {
				want, ok := tc.want[d.Key]
				if !ok {
					want = installation.Get(d.Key)
				}
				if v := got.Get(d.Key); v != want {
					t.Errorf("%s is %d, want %d", d.Key, v, want)
				}
				if v := other.Get(d.Key); v != installation.Get(d.Key) {
					t.Errorf("%s of another app is %d", d.Key, v)
				}
			}
			g.lower(nil)
			if v := g.releases.Limits(testOrg, testApp, testEnv).Get(limits.UssdMenuItemsPerScreen); v != installation.Get(limits.UssdMenuItemsPerScreen) {
				t.Errorf("a limit that is not lowered any more is %d", v)
			}
		})
	}
}

// Verifies: LIM-002, CHN-010.
// A release runs under the limits of its app. When they change it is opened
// anew, once, and the sessions that have it keep it. A size that is lowered
// below that of a published release stops nobody from being served, also after
// a restart.
func TestReleaseRunsUnderTheLimits_LIM_002(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	first := g.want(Caller{}, 1).Release
	next := func() *Serving {
		g.clock.pass(answerTTL)
		return g.want(Caller{}, 1)
	}
	g.lower(map[string]int64{"action.stepsPerRun": 100})
	second := next().Release
	if second == first {
		t.Fatal("the release still runs under the limits it was opened with")
	}
	bundles := g.api.count("GetBundle")
	g.lower(map[string]int64{"action.stepsPerRun": 100, "ussd.notYetKnown": 1})
	if next().Release != second || g.api.count("GetBundle") != bundles {
		t.Error("the release was opened again under the same limits")
	}
	if s, err := g.releases.Pinned(context.Background(), testRef, 1); err != nil || s.Release != second {
		t.Errorf("a pinned session has another release: %v", err)
	}
	if size := g.releases.cache.size(); size != 1 {
		t.Errorf("%d releases in memory, want 1", size)
	}

	g.lower(map[string]int64{"bundle.pageSectionSize": 1})
	next()
	g.start()
	g.api.set(func() { g.api.lowered = map[string]int64{"bundle.pageSectionSize": 1} })
	g.want(Caller{}, 1)
}

// Verifies: LIM-002.
// The limits are asked for with every key that is pressed.
func TestLimitsAreCheapToAsk_LIM_002(t *testing.T) {
	g := newRig(t)
	g.lower(map[string]int64{"ussd.screensPerSession": 5})
	var set limits.Set
	if n := testing.AllocsPerRun(100, func() { set = g.releases.Limits(testOrg, testApp, testEnv) }); n != 0 || set.IsZero() {
		t.Errorf("asking for the limits takes %v allocations", n)
	}
}
