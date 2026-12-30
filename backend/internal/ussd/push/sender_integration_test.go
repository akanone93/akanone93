// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push_test

import (
	"errors"
	"fmt"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// prompt is a prompt of the app's server that may go once the use is on.
func (w *world) prompt(key string) push.Prompt {
	return push.Prompt{
		App: w.App, Environment: "production", To: ownNumber, Plugin: "notes", Page: "home",
		Params: map[string]string{"amount": amount}, IdempotencyKey: key,
	}
}

// Verifies: USSD-029.
func TestNameOnEveryScreen_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	for i, c := range []struct {
		name     string
		use      push.Use
		pin      bool
		screen   push.Screen
		want     string
		encoding adapter.Encoding
	}{
		{"a prompt", push.UseServerPrompt, false, push.Screen{Text: "Pay?\n1. Yes"}, "Demo Bank\nPay?\n1. Yes", adapter.EncodingGSM7},
		{"a confirmation", push.UseConfirmation, false, push.Screen{Text: "Sent", End: true}, "Demo Bank\nSent", adapter.EncodingGSM7},
		{"a PIN", push.UseConfirmation, true, push.Screen{Text: "PIN:", AsksPIN: true}, "Demo Bank\nPIN:", adapter.EncodingGSM7},
		{"a screen in Amharic", push.UseServerPrompt, false, push.Screen{Text: "ይክፈሉ?"}, "Demo Bank\nይክፈሉ?", adapter.EncodingUCS2},
		{"a screen that has it already", push.UseServerPrompt, false, push.Screen{Text: "Demo Bank\nPay?"}, "Demo Bank\nPay?", adapter.EncodingGSM7},
	} {
		w.sessions.first = c.screen
		r := w.request(c.name)
		r.Use, r.PIN, r.ActedAt = c.use, c.pin, w.Now
		id := w.send(r)
		w.pass()
		w.wantRow(id, row{State: push.StateSent})
		shown := w.operator.Pushes()
		if len(shown) != i+1 {
			t.Fatalf("%s: %d screens were shown, want %d", c.name, len(shown), i+1)
		}
		got := shown[i]
		if got.Text != c.want || got.Encoding != c.encoding || got.Reply == c.screen.End {
			t.Errorf("%s: the screen is %q in %v, want %q in %v", c.name, got.Text, got.Encoding, c.want, c.encoding)
		}
		if got.MSISDN != ownNumber || got.ShortCode != "847" {
			t.Errorf("%s went to another person or from another code", c.name)
		}
	}
	// Whoever answers goes on with a session that is kept under the
	// operator's ID and knows whose name it has to show.
	for _, o := range w.sessions.opened {
		if o.Heading != demoBank || o.Scope != w.scope() || o.Adapter != w.adapter {
			t.Error("a session opened without the name or in another place")
		}
	}
	if len(w.sessions.opened) != 5 {
		t.Errorf("%d sessions are kept, want 5", len(w.sessions.opened))
	}
}

// Verifies: USSD-029.
func TestDeliveryDecidesAgain_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	have := w.allOn()
	noon := w.Now

	id := w.send(w.request("consent"))
	w.agree(ownNumber, false)
	w.pass()
	w.wantRow(id, row{State: push.StateFailed, Reason: "consent"})
	w.agree(ownNumber, true)

	// The clock of Addis Ababa shows 20:58, and 21:00 when the push leaves.
	w.later(5*time.Hour + 58*time.Minute)
	id = w.send(w.request("quiet"))
	w.later(2 * time.Minute)
	w.pass()
	w.wantRow(id, row{State: push.StateFailed, Reason: "quietHours"})
	w.Now = noon

	// A page asks for a PIN although the push did not say so.
	w.sessions.first = push.Screen{Text: "PIN:", AsksPIN: true}
	id = w.send(w.request("pin"))
	w.pass()
	w.wantRow(id, row{State: push.StateFailed, Reason: "pinWindow"})

	// The window closes while the push waits.
	late := w.request("late")
	late.PIN, late.ActedAt = true, w.Now.Add(-w.window+time.Second)
	id = w.send(late)
	w.later(time.Second)
	w.pass()
	w.wantRow(id, row{State: push.StateExpired})
	w.Now = noon

	id = w.send(w.request("off"))
	w.put(w.wanted(have.Version, true, false, true))
	w.pass()
	w.wantRow(id, row{State: push.StateFailed, Reason: "off"})
	if n := len(w.operator.Pushes()); n != 0 {
		t.Errorf("%d screens were shown, want none", n)
	}
}

// Verifies: USSD-029.
func TestHandOver_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	notReady := fmt.Errorf("the link for %s is down: %w", ownNumber, push.ErrNotSent)

	// What the operator certainly does not have is tried again.
	w.operator.fail = func(attempt int) error {
		if attempt == 1 {
			return notReady
		}
		return nil
	}
	id := w.send(w.request("again"))
	w.pass()
	w.wantRow(id, row{State: push.StateQueued, Reason: "not-sent", Body: true})
	w.pass()
	if w.operator.calls != 1 {
		t.Error("the push was tried again at once")
	}
	w.later(5 * time.Second)
	w.pass()
	w.wantRow(id, row{State: push.StateSent})

	// What the person may have seen is not.
	w.operator.fail = func(int) error { return errors.New("no answer about " + ownNumber) }
	id = w.send(w.request("unclear"))
	w.pass()
	w.wantRow(id, row{State: push.StateFailed, Reason: "unclear"})

	// A connection that cannot push will not learn it.
	w.operator.fail = func(int) error { return adapter.Missing("push") }
	id = w.send(w.request("missing"))
	w.pass()
	w.wantRow(id, row{State: push.StateFailed, Reason: plxerr.AdapterCapabilityMissing.String()})

	// The attempts end within the life of a push.
	w.operator.fail = func(int) error { return notReady }
	id = w.send(w.request("given up"))
	for range 5 {
		w.pass()
		w.later(80 * time.Second / 2)
	}
	w.wantRow(id, row{State: push.StateFailed, Reason: "not-sent"})

	w.operator.fail = nil
	w.sessions.broken = errors.New("the session store is full")
	id = w.send(w.request("lost"))
	w.pass()
	w.wantRow(id, row{State: push.StateFailed, Reason: "session"})
	w.sessions.broken = nil
	wantClean(t, "the log", w.logs.String())
}

// Verifies: CHN-030, USSD-029.
//
// A push is metered when the operator took it, and only then.
func TestWhatTheOperatorTookIsMetered_CHN_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	var sent []push.Scope
	s, err := push.NewSender(push.SenderOptions{
		DB: w.DB, Keys: w.keys, Consents: w.consents, Adapters: w.operator, Sessions: w.sessions, Now: w.Clock,
		Sent: func(at push.Scope) { sent = append(sent, at) },
	})
	if err != nil {
		t.Fatal(err)
	}
	w.operator.fail = func(int) error { return adapter.Missing("push") }
	w.send(w.request("refused"))
	if _, err := s.Pass(w.ctx); err != nil {
		t.Fatal(err)
	}
	w.operator.fail = nil
	w.send(w.request("taken"))
	if _, err := s.Pass(w.ctx); err != nil {
		t.Fatal(err)
	}
	if len(sent) != 1 || sent[0] != w.scope() {
		t.Errorf("the pushes %v were metered, want one of the app", sent)
	}
}

// Verifies: USSD-029.
func TestNumberIsSealedAndForgotten_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	tenant := storage.Tenant{OrganizationID: w.Org}
	stored := func() string {
		return w.text(tenant, `SELECT coalesce((SELECT string_agg(p::text, E'\n') FROM ussd_pushes p), '') || coalesce((SELECT string_agg(a::text, E'\n') FROM ussd_push_actions a), '')
			|| coalesce((SELECT string_agg(l::text, E'\n') FROM audit_log l), '')`)
	}
	if err := w.svc.Acted(w.ctx, w.scope(), ownNumber); err != nil {
		t.Fatal(err)
	}
	sent, waiting, dead := w.send(w.request("sent")), "", ""
	wantClean(t, "the database while a push waits", stored())
	if hidden := w.text(tenant, `SELECT encode(sealed, 'escape') FROM ussd_pushes`); hidden == "" {
		t.Error("the number of a waiting push is not kept")
	} else {
		wantClean(t, "the sealed column", hidden)
	}
	w.pass()
	w.wantRow(sent, row{State: push.StateSent})

	// One that nobody sends is forgotten, too, and so is one whose sender
	// died: the person may have seen it.
	waiting = w.send(w.request("waiting"))
	w.later(5 * time.Minute)
	dead = w.send(w.request("dead"))
	w.exec(`UPDATE ussd_pushes SET state = 'sending', attempts = 1, next_attempt_at = $2 WHERE id = $1`, dead, w.Now)
	if _, err := w.svc.Sweep(w.ctx, w.Org); err != nil {
		t.Fatal(err)
	}
	w.wantRow(waiting, row{State: push.StateExpired})
	w.wantRow(dead, row{State: push.StateFailed, Reason: "unclear"})
	wantClean(t, "the database at the end", stored())
	wantClean(t, "the log", w.logs.String())
	if !strings.Contains(w.logs.String(), sent) {
		t.Error("the log does not name the push that was sent")
	}

	entries := w.Audit(t, audit.USSDPushQueued)
	if len(entries) != 3 || entries[0].TargetID != sent || !strings.Contains(entries[0].Detail, "serverPrompt of notes/home without a PIN") {
		t.Errorf("the audit log has %d entries, want 3 that say what opened", len(entries))
	}
}

// Verifies: USSD-029.
func TestSweepAndList_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	if err := w.svc.Acted(w.ctx, w.scope(), ownNumber); err != nil {
		t.Fatal(err)
	}
	first := w.send(w.request("1"))
	w.pass()
	second := w.send(w.request("2"))
	list, err := w.svc.List(w.ctx, w.Viewer, w.App, "production", storage.Cursor{}, 10)
	if err != nil || len(list) != 2 || list[0].ID != second || list[0].State != push.StateQueued || list[1].ID != first || list[1].State != push.StateSent {
		t.Fatalf("the list has %d records in another order or state, %v", len(list), err)
	}
	next, err := w.svc.List(w.ctx, w.Viewer, w.App, "production", storage.Cursor{ID: second}, 10)
	if err != nil || len(next) != 1 || next[0].ID != first {
		t.Errorf("the page after the newest has %d records, %v", len(next), err)
	}
	w.later(365 * 10 * 24 * time.Hour)
	if n, err := w.svc.Sweep(w.ctx, w.Org); err != nil || n != 2 {
		t.Errorf("the sweep deleted %d old records, want 2, %v", n, err)
	}
	if n := w.text(storage.Tenant{OrganizationID: w.Org}, `SELECT count(*)::text FROM ussd_push_actions`); n != "0" {
		t.Errorf("%s actions are remembered for ever", n)
	}
}

// Verifies: USSD-029.
func TestDatabaseRole_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	db := w.asRole()
	w.allOn()
	id := w.send(w.request("k"))
	s := w.newSender(db)
	if _, err := s.Pass(w.ctx); err != nil {
		t.Fatal(err)
	}
	w.wantRow(id, row{State: push.StateSent})
}

// Verifies: USSD-029.
func TestSenderRuns_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	id := w.send(w.request("k"))
	if err := w.sender.Start(w.ctx); err != nil {
		t.Fatal(err)
	}
	if err := w.sender.Start(w.ctx); err == nil {
		t.Error("the sender started twice")
	}
	for deadline := time.Now().Add(20 * time.Second); w.row(id).State != push.StateSent && time.Now().Before(deadline); {
		time.Sleep(20 * time.Millisecond)
	}
	if err := w.sender.Stop(w.ctx); err != nil {
		t.Fatal(err)
	}
	w.wantRow(id, row{State: push.StateSent})
}

// Verifies: USSD-029.
func TestPrompt_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	have := w.put(w.wanted(0, true, false, true))
	attempt := func(change func(*push.Prompt)) error {
		in := w.prompt(w.NewID(t))
		change(&in)
		_, err := w.svc.Prompt(w.ctx, w.Owner, in)
		return err //nolint:wrapcheck // a test
	}
	wantRefusal(t, "a prompt that is switched off", attempt(func(*push.Prompt) {}), plxerr.PushNotAllowed, "off")
	w.put(w.wanted(have.Version, true, true, true))

	for _, c := range []struct {
		what   string
		change func(*push.Prompt)
		want   plxerr.Code
	}{
		{"an unknown plugin", func(p *push.Prompt) { p.Plugin = "other" }, plxerr.ResourceNotFound},
		{"an unknown page", func(p *push.Prompt) { p.Page = "other" }, plxerr.ResourceNotFound},
		{"a page that is not on the channel", func(p *push.Prompt) { p.Page = "hidden" }, plxerr.ResourceNotFound},
		{"an environment without a release", func(p *push.Prompt) { p.Environment = "development" }, plxerr.ResourceNotFound},
		{"a missing parameter", func(p *push.Prompt) { p.Params = nil }, plxerr.InvalidFormat},
		{"a text as a parameter", func(p *push.Prompt) { p.Params["text"] = amount }, plxerr.InvalidFormat},
		{"nobody", func(p *push.Prompt) { p.To = "" }, plxerr.InvalidFormat},
		{"two people", func(p *push.Prompt) { p.EndUser = "customer-7" }, plxerr.InvalidFormat},
		{"an unknown end user", func(p *push.Prompt) { p.To, p.EndUser = "", "customer-8" }, plxerr.ResourceNotFound},
	} {
		wantRefusal(t, c.what, attempt(c.change), c.want, "")
	}
	_, err := w.svc.Prompt(w.ctx, w.Viewer, w.prompt("k"))
	wantRefusal(t, "a prompt of a viewer", err, plxerr.PermissionDenied, "")
	wantRefusal(t, "a PIN nobody waits for", attempt(func(p *push.Prompt) { p.PIN = true }), plxerr.PushNotAllowed, "pinWindow")
	unknowing := w.service(func(o *push.Options) { o.People = nil })
	in := w.prompt("k")
	in.To, in.EndUser = "", "customer-7"
	_, err = unknowing.Prompt(w.ctx, w.Owner, in)
	wantRefusal(t, "an end user on a server that knows none", err, plxerr.PreconditionFailed, "")

	byUser, err := w.svc.Prompt(w.ctx, w.Owner, in)
	if err != nil {
		t.Fatal(err)
	}
	if byNumber, err := w.svc.Prompt(w.ctx, w.Owner, w.prompt("k")); err != nil || byNumber != byUser {
		t.Errorf("the end user and their number are two people, %v", err)
	}
	w.pass()
	w.wantRow(byUser, row{State: push.StateSent})

	delete(w.fsys, "plugins/notes/pages/hidden.page.json")
	merge(t, w.fsys, "app.json", `{"capabilities": {"messaging": ["sms"]}}`)
	wantRefusal(t, "a plugin the app does not let push", attempt(func(*push.Prompt) {}), plxerr.PushNotAllowed, "capability")
}
