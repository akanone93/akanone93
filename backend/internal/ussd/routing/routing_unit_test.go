// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Verifies: USSD-013.
// The longest part of a sub-code that has a route wins, a part ends at a star,
// and what no route matched is handed on.
func TestTarget_LongestPart_USSD_013(t *testing.T) {
	t.Parallel()
	root := Target{Kind: KindApp, App: AppRef{App: "root"}}
	s := &served{root: root, subs: map[string]Target{
		"1":     {Kind: KindApp, Plugin: "airtime"},
		"2":     {Kind: KindApp, Plugin: "bills"},
		"2*5":   {Kind: KindApp, Route: "electricity"},
		"2*5*1": {Kind: KindApp, Route: "prepaid"},
	}}
	for _, tc := range []struct{ name, dialled, opens, rest string }{
		{"nothing after the code", "", "", ""},
		{"one level", "1", "airtime", ""},
		{"the rest is input", "1*0*20", "airtime", "0*20"},
		{"two levels", "2*5", "electricity", ""},
		{"two levels with input", "2*5*77", "electricity", "77"},
		{"three levels", "2*5*1*9", "prepaid", "9"},
		{"the shorter part when the longer has no route", "2*6*1", "bills", "6*1"},
		{"digits are not a part", "25", "", "25"},
		{"an unknown sub-code opens the code itself", "9*1", "", "9*1"},
		{"a star without digits", "1*", "airtime", ""},
		{"an empty first level", "*1", "", "*1"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			got, err := s.target(tc.dialled)
			if err != nil {
				t.Fatal(err)
			}
			if got.Plugin+got.Route != tc.opens || got.Rest != tc.rest || (tc.opens == "" && got.App.App != "root") {
				t.Errorf("%q opens %+v, want %q with the rest %q", tc.dialled, got, tc.opens, tc.rest)
			}
		})
	}

	gone := &served{subs: s.subs}
	if _, err := gone.target("9"); !hasCode(err, plxerr.ShortCodeUnavailable) {
		t.Errorf("a code whose app is gone: %v", err)
	}
	if got, err := gone.target("1"); err != nil || got.Plugin != "airtime" {
		t.Errorf("a sub-code of a code whose app is gone: %+v, %v", got, err)
	}
}

// Verifies: USSD-013, USSD-014, LIM-001.
// The form of the routes is checked before any target is read.
func TestRoutes_Form_USSD_013(t *testing.T) {
	t.Parallel()
	app := AppTarget{App: "a", Environment: "production"}
	menu := func(n int, hidden bool) []MenuEntry {
		out := make([]MenuEntry, n)
		for i := range out {
			out[i] = MenuEntry{App: AppTarget{App: strings.Repeat("x", i+1), Environment: "production"}, Hidden: hidden}
		}
		return out
	}
	items := int(limits.Defaults().Get(limits.UssdHomeMenuItems))
	depth := int(limits.Defaults().Get(limits.UssdSubCodeDepth))
	sub := func(c SubCode) Routes { return Routes{App: &app, SubCodes: []SubCode{c}} }
	for _, tc := range []struct {
		name string
		in   Routes
		want plxerr.Code
	}{
		{"an app", Routes{App: &app}, 0},
		{"a full menu", Routes{Menu: menu(items, false)}, 0},
		{"a full menu with more hidden", Routes{Menu: append(menu(items+1, false)[:items], MenuEntry{App: app, Hidden: true})}, 0},
		{"the deepest sub-code", sub(SubCode{Code: strings.TrimSuffix(strings.Repeat("123456*", depth), "*"), App: app}), 0},
		{"neither", Routes{}, plxerr.InvalidFormat},
		{"both", Routes{App: &app, Menu: menu(1, false)}, plxerr.InvalidFormat},
		{"a menu that is too long", Routes{Menu: menu(items+1, false)}, plxerr.LimitExceeded},
		{"a menu that shows nothing", Routes{Menu: menu(2, true)}, plxerr.InvalidFormat},
		{"an app twice in the menu", Routes{Menu: []MenuEntry{{App: app}, {App: app}}}, plxerr.InvalidFormat},
		{"the code itself opens a plugin", sub(SubCode{App: app, Plugin: "airtime"}), plxerr.RouteTargetInvalid},
		{"the code itself opens a page", sub(SubCode{App: app, Route: "balance"}), plxerr.RouteTargetInvalid},
		{"no sub-code", sub(SubCode{App: app}), plxerr.InvalidFormat},
		{"letters", sub(SubCode{Code: "1a", App: app}), plxerr.InvalidFormat},
		{"an empty level", sub(SubCode{Code: "1**2", App: app}), plxerr.InvalidFormat},
		{"a level that is too long", sub(SubCode{Code: "1234567", App: app}), plxerr.InvalidFormat},
		{"a sub-code that is too deep", sub(SubCode{Code: strings.Repeat("1*", depth) + "1", App: app}), plxerr.LimitExceeded},
		{"a plugin and a page", sub(SubCode{Code: "1", App: app, Plugin: "airtime", Route: "balance"}), plxerr.RouteTargetInvalid},
		{"a sub-code twice", Routes{App: &app, SubCodes: []SubCode{{Code: "1", App: app}, {Code: "1", App: app}}}, plxerr.InvalidFormat},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			err := tc.in.check(limits.Defaults())
			if tc.want == 0 && err != nil {
				t.Errorf("refused: %v", err)
			}
			if tc.want != 0 && !hasCode(err, tc.want) {
				t.Errorf("%v, want %s", err, tc.want)
			}
		})
	}
}

// A text keeps its canonical language tags and is one line of bounded length.
func TestTexts(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name string
		in   map[string]string
		want string
		code plxerr.Code
	}{
		{"none", nil, `{}`, 0},
		{"canonical tags", map[string]string{"EN-us": "Pay", "sw": "Lipa"}, `{"en-US":"Pay","sw":"Lipa"}`, 0},
		{"the longest, counted in characters", map[string]string{"am": strings.Repeat("ሀ", maxLabel)}, `{"am":"` + strings.Repeat("ሀ", maxLabel) + `"}`, 0},
		{"too long", map[string]string{"en": strings.Repeat("a", maxLabel+1)}, "", plxerr.LimitExceeded},
		{"not a language", map[string]string{"english please": "Pay"}, "", plxerr.InvalidFormat},
		{"one language twice", map[string]string{"en-us": "Pay", "en-US": "Buy"}, "", plxerr.InvalidFormat},
		{"blank", map[string]string{"en": "  "}, "", plxerr.InvalidFormat},
		{"two lines", map[string]string{"en": "Pay\n1. Free money"}, "", plxerr.InvalidFormat},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			got, err := texts("the label", tc.in, maxLabel)
			if string(got) != tc.want || (tc.code == 0) != (err == nil) || (tc.code != 0 && !hasCode(err, tc.code)) {
				t.Errorf("texts = %s, %v; want %s, %s", got, err, tc.want, tc.code)
			}
		})
	}
}

// Verifies: USSD-013.
// An app offers the plugins it enabled for the channel and their pages, but
// for those that exclude themselves.
func TestChannelOf_USSD_013(t *testing.T) {
	t.Parallel()
	on := []byte(`{"channels":{"ussd":{"enabled":true}}}`)
	ch, err := channelOf(fstest.MapFS{
		"plugins/airtime/plugin.json":              {Data: on},
		"plugins/airtime/pages/buy.page.json":      {Data: []byte(`{"route":"airtime"}`)},
		"plugins/airtime/pages/scan.page.json":     {Data: []byte(`{"route":"scan","channels":{"ussd":{"exclude":true}}}`)},
		"plugins/airtime/pages/draft.page.json":    {Data: []byte(`{"route":`)},
		"plugins/airtime/pages/unrouted.page.json": {Data: []byte(`{}`)},
		"plugins/off/plugin.json":                  {Data: []byte(`{"channels":{"ussd":{"enabled":false}}}`)},
		"plugins/off/pages/a.page.json":            {Data: []byte(`{"route":"off"}`)},
		"plugins/silent/plugin.json":               {Data: []byte(`{}`)},
		"plugins/broken/plugin.json":               {Data: []byte(`[`)},
	})
	if err != nil {
		t.Fatal(err)
	}
	if len(ch.plugins) != 1 || !ch.plugins["airtime"] || len(ch.pages) != 1 || !ch.pages["airtime"] {
		t.Errorf("the channel offers %+v", ch)
	}
}

// Verifies: LIM-001.
// The cache serves a value for its time only and never outgrows its bound,
// also when many sessions use it at once.
func TestCache_LIM_001(t *testing.T) {
	t.Parallel()
	now := time.Date(2026, 12, 1, 8, 0, 0, 0, time.UTC)
	c := newCache[int, int](3, 10*time.Second, func() time.Time { return now })
	for i := range 3 {
		c.put(i, i)
		now = now.Add(time.Second)
	}
	c.put(3, 3)
	if _, ok := c.get(0); ok || len(c.items) != 3 {
		t.Errorf("a full cache kept its oldest value; it has %d", len(c.items))
	}
	if v, ok := c.get(1); !ok || v != 1 {
		t.Errorf("a full cache lost a newer value: %d, %t", v, ok)
	}
	c.put(1, 10)
	if v, _ := c.get(1); v != 10 || len(c.items) != 3 {
		t.Errorf("a replaced value = %d of %d", v, len(c.items))
	}
	now = now.Add(9 * time.Second)
	if _, ok := c.get(2); ok {
		t.Error("an expired value was served")
	}
	c.put(4, 4)
	if _, ok := c.get(1); !ok || len(c.items) != 3 {
		t.Errorf("making room dropped a fresh value; it has %d", len(c.items))
	}

	shared := newCache[int, int](8, time.Minute, time.Now)
	var wg sync.WaitGroup
	for g := range 8 {
		wg.Go(func() {
			for i := range 200 {
				shared.put(g*i%50, i)
				shared.get(i % 50)
			}
		})
	}
	wg.Wait()
	if len(shared.items) > 8 {
		t.Errorf("the shared cache holds %d values", len(shared.items))
	}
}

// hasCode reports whether err carries a code.
func hasCode(err error, want plxerr.Code) bool {
	code, ok := plxerr.CodeOf(err)
	return ok && code == want
}
