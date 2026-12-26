// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"strings"
	"sync"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// Verifies: CHN-009.
func TestPageStack_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	if s.top() != nil || s.pop() || s.Release() != 7 {
		t.Error("a new session has a page")
	}
	home, _ := s.rel.route("home")
	if _, err := s.replace(home, nil, nil); err != nil || len(s.pages) != 1 {
		t.Fatalf("%d pages, %v", len(s.pages), err)
	}
	first := s.top()
	openDetail(t, s, nil)
	if err := s.top().state.view().write("plugin.visits", int64(9), false); err != nil {
		t.Fatal(err)
	}
	if !s.pop() || s.top() != first || s.pop() {
		t.Error("pop does not go back to the first page")
	}
	if got := first.state.view().read([]string{"plugin", "visits"}); got != int64(9) {
		t.Errorf("the plugin's state is %v after its page closed", got)
	}
	detail, _ := s.rel.route("detail")
	if in, err := s.replace(detail, pxl.Map{"itemId": "2", "secret": "y"}, nil); err != nil || len(s.pages) != 1 || s.top() != in {
		t.Errorf("replace leaves %d pages, %v", len(s.pages), err)
	}
	if _, err := s.replace(detail, nil, nil); err == nil || len(s.pages) != 1 {
		t.Errorf("a refused replace leaves %d pages, %v", len(s.pages), err)
	}
	if n := len(s.plugins[s.rel.plugins[0].id].inner); n != 1 {
		t.Errorf("the plugin still tells %d scopes of its changes, want 1", n)
	}
	excluded := *detail
	excluded.excluded = true
	_, err := s.push(&excluded, nil, nil)
	wantCode(t, err, plxerr.ChannelElementRefused)
}

// Verifies: CHN-009.
func TestPageParametersAreChecked_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	detail, _ := s.rel.route("detail")
	_, err := s.push(detail, pxl.Map{"count": "0911223344", "extra": true}, nil)
	wantCode(t, err, plxerr.RouteParametersInvalid)
	if err == nil || !strings.HasSuffix(err.Error(), "route detail: count is not a int; extra is not declared; itemId is missing; secret is missing") {
		t.Errorf("error %v", err)
	}
	if len(s.pages) != 0 {
		t.Error("a refused page is open")
	}
	got, err := paramsOfText(detail.params, map[string]string{"count": "12", "day": "2026-01-02", "itemId": "a", "other": "b"})
	if err != nil || got["count"] != int64(12) || got["itemId"] != "a" || got["other"] != "b" || got["day"].(pxl.Date).String() != "2026-01-02" {
		t.Errorf("parameters %v, %v", got, err)
	}
	_, err = paramsOfText(detail.params, map[string]string{"count": "0911223344x"})
	wantCode(t, err, plxerr.RouteParametersInvalid)
	if err != nil && strings.Contains(err.Error(), "0911") {
		t.Error("the error shows the value")
	}
}

func TestValuesFromText(t *testing.T) {
	t.Parallel()
	types := openState(t).app.types
	for _, c := range []struct {
		typ, text string
		ok        bool
	}{
		{"bool", "true", true},
		{"bool", "yes", false},
		{"int", "-4", true},
		{"int", "4.0", false},
		{"double", "1e3", true},
		{"double", "NaN", false},
		{"decimal", "12.50", true},
		{"decimal", "a", false},
		{"dateTime", "2026-01-01T00:00:00Z", true},
		{"date", "1 May", false},
		{"list<int>", "1", false},
	} {
		typ, err := types.ParseType(c.typ)
		if err != nil {
			t.Fatal(err)
		}
		if _, ok := fromText(typ, c.text); ok != c.ok {
			t.Errorf("%s from %q: %t", c.typ, c.text, ok)
		}
	}
	if _, ok := fromText(nil, "x"); ok {
		t.Error("a value of no type")
	}
}

// Verifies: CHN-009.
func TestUserContext_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{identity: Identity{Authenticated: true, User: map[string]json.RawMessage{
		"tier": json.RawMessage(`"gold"`), "fullName": json.RawMessage(`97531`), "phone": json.RawMessage(`"0911223344"`),
	}}})
	if s.user["tier"] != "gold" || s.user["fullName"] != nil || s.user["authenticated"] != true || len(s.user) != 3 {
		t.Errorf("user %v", s.user)
	}
	problems := s.takeProblems()
	if len(problems) != 2 {
		t.Fatalf("problems %v", problems)
	}
	for _, p := range problems {
		wantCode(t, p, plxerr.UserContextInvalid)
		if strings.Contains(p.Error(), "0911") || strings.Contains(p.Error(), "97531") {
			t.Errorf("the problem shows a value: %v", p)
		}
	}
	s.setIdentity(Identity{User: map[string]json.RawMessage{"tier": json.RawMessage(`{`)}})
	if s.user["tier"] != nil || s.app.values["greeting"] != "en out" {
		t.Errorf("user %v, greeting %v", s.user, s.app.values["greeting"])
	}
}

// Verifies: CHN-009.
func TestComponentState_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	in := openDetail(t, s, nil)
	tally, _ := in.model.plugin.component(tallyID)
	show := func(label string) *scopeState {
		st, err := in.component("a", tally, in.state.view(), pxl.Map{"label": label}, nil)
		if err != nil {
			t.Fatal(err)
		}
		return st
	}
	st := show("one")
	if err := st.view().write("component.taps", int64(3), false); err != nil {
		t.Fatal(err)
	}
	text := tally.nodes[tally.nodes[0].children[0]].props[0].value
	if show("two") != st {
		t.Error("the component's state starts again when its props change")
	}
	if got, err := eval(text, st.view()); err != nil || got != "two 3 0" {
		t.Errorf("the component shows %v, %v", got, err)
	}
	secret, err := in.component("a", tally, in.state.view(), pxl.Map{"label": "x"}, map[string]bool{"label": true})
	if err != nil || !secret.view().readsSensitive(text) {
		t.Errorf("a sensitive prop is not sensitive in the component: %v", err)
	}
	other := *tally
	next, err := in.component("a", &other, in.state.view(), nil, nil)
	if err != nil || next == st || next.values["taps"] != int64(0) || len(in.state.inner) != 1 {
		t.Errorf("another component at the same place keeps the state: %v, %v", next.values, err)
	}
}

// Two sessions of one release run at the same time.
// Verifies: CHN-009, CHN-026.
func TestSessionsShareARelease_CHN_009(t *testing.T) {
	t.Parallel()
	r := openState(t)
	detail, _ := r.route("detail")
	var wg sync.WaitGroup
	for i := range 8 {
		wg.Go(func() {
			locale, want := "en", "4 notes"
			if i%2 == 0 {
				locale, want = "am", "4 ማስታወሻዎች"
			}
			s, err := newSession(r, testHost{}, sessionOptions{locale: locale})
			if err != nil {
				t.Error(err)
				return
			}
			in, err := s.push(detail, pxl.Map{"itemId": "1", "secret": "x"}, nil)
			if err != nil {
				t.Error(err)
				return
			}
			for n := range int64(5) {
				if err := in.state.view().write("page.n", n, false); err != nil {
					t.Error(err)
				}
			}
			got, err := eval(detail.nodes[detail.nodes[0].children[0]].props[0].value, in.state.view())
			if err != nil || got != want {
				t.Errorf("%s shows %v, %v", locale, got, err)
			}
			if _, err := s.Snapshot(); err != nil {
				t.Error(err)
			}
		})
	}
	wg.Wait()
}
