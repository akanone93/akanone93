// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// usedSession has something in every part of a snapshot.
func usedSession(t testing.TB, r *Release) *Session {
	t.Helper()
	s := startSession(t, r, sessionOptions{locale: "am", subject: "user-1", identity: Identity{Authenticated: true, User: map[string]json.RawMessage{
		"tier": json.RawMessage(`"gold & <silver>"`), "fullName": json.RawMessage(`"SECRET-name"`),
	}}})
	home, _ := r.route("home")
	if _, err := s.push(home, nil, nil); err != nil {
		t.Fatal(err)
	}
	in := openDetail(t, s, pxl.Map{"secret": "SECRET-param", "day": pxl.Date(20_000)})
	tally, _ := in.model.plugin.component(tallyID)
	c, err := in.component("root/3", tally, in.state.view(), pxl.Map{"label": "x"}, nil)
	if err != nil {
		t.Fatal(err)
	}
	e := c.view()
	for _, w := range []struct {
		path      string
		value     pxl.Value
		sensitive bool
	}{
		{"app.counter", int64(1) << 60, false},
		{"app.token", "SECRET-token", false},
		{"app.price", decimal.New(12345, 3), false},
		{"plugin.draft", pxl.Map{"title": "ሰላም", "done": true}, false},
		{"page.n", int64(6), false},
		{"page.ratio", 1.0, false},
		{"page.note", "SECRET-copy", true},
		{"page.tags", pxl.List{"a"}, false},
		{"page.cost", pxl.Money{Amount: decimal.New(100, 2), Currency: "ETB"}, false},
		{"page.send.values.to", "Abebe", false},
		{"page.send.values.pin", "SECRET-pin", false},
		{"page.send.touched.to", true, false},
		{"component.taps", int64(2), false},
	} {
		if err := e.write(w.path, w.value, w.sensitive); err != nil {
			t.Fatal(err)
		}
	}
	s.parts["run"] = json.RawMessage(`{"step":3}`)
	return s
}

func snapshotOf(t testing.TB, s *Session) []byte {
	t.Helper()
	data, err := s.Snapshot()
	if err != nil {
		t.Fatal(err)
	}
	return data
}

// laterHost is another instance, an hour later.
type laterHost struct{ testHost }

func (h laterHost) Now() time.Time { return h.testHost.Now().Add(time.Hour) }

// Verifies: CHN-012, CHN-009.
func TestSnapshotRoundTrip_CHN_012(t *testing.T) {
	t.Parallel()
	r := openState(t)
	s := usedSession(t, r)
	data := snapshotOf(t, s)
	if !bytes.Equal(data, snapshotOf(t, s)) {
		t.Error("two snapshots of a session differ")
	}
	back, err := restore(r, laterHost{}, data)
	if err != nil {
		t.Fatal(err)
	}
	if now, _ := back.app.view().root(pxl.NowRoot); now.(pxl.DateTime).String() != "2026-03-14T10:30:00+03:00" {
		t.Errorf("the session goes on with the clock of the old instance: %v", now)
	}
	if !bytes.Equal(data, snapshotOf(t, back)) {
		t.Errorf("the restored session has another snapshot:\n%s\n%s", data, snapshotOf(t, back))
	}
	if back.locale.tag != "am-ET" || back.subject != "user-1" || !back.authenticated || len(back.pages) != 2 || string(back.parts["run"]) != `{"step":3}` {
		t.Errorf("restored session %+v", back)
	}
	in := back.top()
	tally, _ := in.model.plugin.component(tallyID)
	c, err := in.component("root/3", tally, in.state.view(), pxl.Map{"label": "x"}, nil)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(data, snapshotOf(t, back)) {
		t.Error("showing the restored component changes the snapshot")
	}
	e := c.view()
	for path, want := range map[string]pxl.Value{
		"app.counter": int64(1) << 60, "app.price": decimal.New(12345, 3), "plugin.draft.title": "ሰላም",
		"page.n": int64(6), "page.twice": int64(12), "page.ratio": 1.0, "page.tags": pxl.List{"a"}, "component.taps": int64(2),
		"params.itemId": "i-1", "params.day": pxl.Date(20_000), "user.tier": "gold & <silver>",
		"page.send.values.to": "Abebe", "page.send.dirty.to": true, "page.send.touched.to": true, "page.send.dirty.amount": false,
		// What is sensitive starts again.
		"app.token": "", "app.hidden": "!", "page.note": "", "params.secret": "", "user.fullName": nil, "page.send.values.pin": "", "page.send.dirty.pin": false,
	} {
		if got := e.read(strings.Split(path, ".")); !sameValue(got, want) {
			t.Errorf("%s is %v, want %v", path, got, want)
		}
	}
	if !e.sensitivePath([]string{"params", "secret"}) {
		t.Error("the parameter is not sensitive any more")
	}
}

// Verifies: CHN-012.
func TestSnapshotHoldsNoSensitiveValue_CHN_012(t *testing.T) {
	t.Parallel()
	r := openState(t)
	s := usedSession(t, r)
	home, _ := r.route("detail")
	if _, err := s.push(home, pxl.Map{"itemId": "SECRET-derived", "secret": "x"}, map[string]bool{"itemId": true}); err != nil {
		t.Fatal(err)
	}
	if data := snapshotOf(t, s); bytes.Contains(data, []byte("SECRET")) {
		t.Error("the snapshot holds a sensitive value")
	}
}

// A snapshot is refused as a whole when anything in it is not what this
// release would have written.
// Verifies: CHN-012, CHN-010.
func TestRestoreIsStrict_CHN_012(t *testing.T) {
	t.Parallel()
	r := openState(t)
	good := string(snapshotOf(t, usedSession(t, r)))
	swap := func(old, now string) string {
		t.Helper()
		if !strings.Contains(good, old) {
			t.Fatalf("the snapshot has no %s:\n%s", old, good)
		}
		return strings.Replace(good, old, now, 1)
	}
	for name, data := range map[string]string{
		"empty":               "",
		"no JSON":             "SECRET",
		"null":                "null",
		"version":             swap(`{"v":1`, `{"v":2`),
		"release":             swap(`"release":7`, `"release":8`),
		"app":                 swap(`"app":"01f0c450`, `"app":"01f0c451`),
		"environment":         swap(`"production"`, `"staging"`),
		"language":            swap(`"locale":"am-ET"`, `"locale":"fr"`),
		"unknown field":       swap(`{"v":1`, `{"v":1,"x":1`),
		"repeated field":      swap(`{"v":1`, `{"v":1,"v":1`),
		"space":               swap(`{"v":1`, `{ "v":1`),
		"something after":     good + "{}",
		"unknown entry":       swap(`"counter":`, `"other":`),
		"computed entry":      swap(`"counter":`, `"doubled":`),
		"sensitive entry":     swap(`"counter":1152921504606846976`, `"token":"SECRET"`),
		"type of an entry":    swap(`"counter":1152921504606846976`, `"counter":"SECRET"`),
		"unknown plugin":      swap(`"plugins":{"01f0`, `"plugins":{"01f1`),
		"plugin entry":        swap(`"draft":{"done":true`, `"draft":{"done":1`),
		"unknown page":        swap(`"page":"01f0`, `"page":"01f1`),
		"unknown parameter":   swap(`"count":2`, `"county":2`),
		"sensitive parameter": swap(`"itemId":"i-1"`, `"itemId":"i-1","secret":"SECRET"`),
		"type of a parameter": swap(`"count":2`, `"count":"SECRET"`),
		"unknown component":   swap(`"component":"01f0`, `"component":"01f1`),
		"unknown form":        swap(`"send":`, `"sent":`),
		"unknown form field":  swap(`"to":"Abebe"`, `"tu":"Abebe"`),
		"sensitive field":     swap(`"to":"Abebe"`, `"pin":"SECRET"`),
		"type of a field":     swap(`"to":"Abebe"`, `"to":7`),
		"mark of no field":    swap(`"touched":["to"]`, `"touched":["tu"]`),
		"unknown attribute":   swap(`"tier":`, `"teer":`),
		"sensitive attribute": swap(`"user":{`, `"user":{"fullName":"SECRET",`),
		"type of attribute":   swap(`"tier":"gold & <silver>"`, `"tier":4`),
	} {
		_, err := restore(r, testHost{}, []byte(data))
		if code, _ := plxerr.CodeOf(err); code != plxerr.TextSessionUnknown {
			t.Errorf("%s: %v", name, err)
		}
		if err != nil && strings.Contains(err.Error(), "SECRET") {
			t.Errorf("%s: the error repeats the snapshot", name)
		}
	}
}

// The state of a component is checked when the component is shown.
// Verifies: CHN-012.
func TestRestoredComponentIsChecked_CHN_012(t *testing.T) {
	t.Parallel()
	r := openState(t)
	data := bytes.Replace(snapshotOf(t, usedSession(t, r)), []byte(`"taps":2`), []byte(`"taps":"2"`), 1)
	s, err := restore(r, testHost{}, data)
	if err != nil {
		t.Fatal(err)
	}
	in := s.top()
	tally, _ := in.model.plugin.component(tallyID)
	_, err = in.component("root/3", tally, in.state.view(), nil, nil)
	wantCode(t, err, plxerr.TextSessionUnknown)
	if len(in.state.inner) != 0 {
		t.Error("the refused component is still told of changes")
	}
}

// Verifies: CHN-012.
func TestSnapshotIsBounded_CHN_012(t *testing.T) {
	t.Parallel()
	small, err := limits.Defaults().Tighten(limits.UssdSessionStateBytes, limits.ScopeApp, 600)
	if err != nil {
		t.Fatal(err)
	}
	r, err := openForTest(stateSource(t), Options{Limits: small, Features: everyFeature})
	if err != nil {
		t.Fatal(err)
	}
	s := startSession(t, r, sessionOptions{})
	data := snapshotOf(t, s)
	if _, err := restore(r, testHost{}, data); err != nil {
		t.Error(err)
	}
	if err := openDetail(t, s, nil).state.view().write("page.tags", pxl.List{strings.Repeat("x", 600)}, false); err != nil {
		t.Fatal(err)
	}
	_, err = s.Snapshot()
	wantCode(t, err, plxerr.LimitExceeded)
	_, err = restore(r, testHost{}, bytes.Repeat([]byte(" "), 601))
	wantCode(t, err, plxerr.LimitExceeded)
}

// Whatever restore accepts is a session whose own snapshot is accepted and
// stays the same.
// Verifies: CHN-012.
func FuzzRestore(f *testing.F) {
	r := openState(f)
	good := snapshotOf(f, usedSession(f, r))
	f.Add(good)
	f.Add(snapshotOf(f, startSession(f, r, sessionOptions{})))
	f.Add([]byte(`{"v":1}`))
	f.Add(bytes.Replace(good, []byte(`"n":6`), []byte(`"n":-9223372036854775808`), 1))
	f.Fuzz(func(t *testing.T, data []byte) {
		s, err := restore(r, testHost{}, data)
		if err != nil {
			if code, ok := plxerr.CodeOf(err); !ok || (code != plxerr.TextSessionUnknown && code != plxerr.LimitExceeded) {
				t.Fatalf("restore fails with %v", err)
			}
			return
		}
		once := snapshotOf(t, s)
		again, err := restore(r, testHost{}, once)
		if err != nil {
			t.Fatalf("its own snapshot is refused: %v", err)
		}
		if !bytes.Equal(once, snapshotOf(t, again)) {
			t.Fatal("the snapshot changes")
		}
	})
}
