// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push_test

import (
	"context"
	"fmt"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// Verifies: USSD-029.
func TestRefusals_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	attempt := func(change func(*push.Request)) error {
		r := w.request(w.NewID(t))
		change(&r)
		_, err := w.svc.Send(w.ctx, nil, r)
		return err //nolint:wrapcheck // a test
	}
	same := func(*push.Request) {}
	confirmation := func(r *push.Request) { r.Use = push.UseConfirmation }
	pin := func(r *push.Request) { r.PIN = true }

	wantRefusal(t, "a push without settings", attempt(same), plxerr.PushNotAllowed, "off")
	have := w.put(w.wanted(0, true, false, false))
	wantRefusal(t, "a prompt with only confirmations on", attempt(same), plxerr.PushNotAllowed, "off")
	have = w.put(w.wanted(have.Version, false, true, false))
	wantRefusal(t, "a confirmation with only prompts on", attempt(confirmation), plxerr.PushNotAllowed, "off")
	wantRefusal(t, "a PIN that is switched off", attempt(pin), plxerr.PushNotAllowed, "off")
	w.put(w.wanted(have.Version, true, true, true))

	wantRefusal(t, "a plugin without the capability", attempt(func(r *push.Request) {
		r.Capabilities = []schema.MessagingCapability{schema.MessagingCapabilitySms}
	}), plxerr.PushNotAllowed, "capability")
	wantRefusal(t, "somebody who never agreed", attempt(func(r *push.Request) { r.To = otherNumber }), plxerr.PushNotAllowed, "consent")
	w.agree(ownNumber, false)
	wantRefusal(t, "somebody who agrees no more", attempt(same), plxerr.PushNotAllowed, "consent")
	w.agree(ownNumber, true)

	noon := w.Now
	w.later(6 * time.Hour) // 21:00 in Addis Ababa
	wantRefusal(t, "the first minute of the quiet hours", attempt(same), plxerr.PushNotAllowed, "quietHours")
	w.Now = noon

	w.exec(`INSERT INTO ussd_settings (app_id, environment_id, organization_id, version, paused, updated_by) VALUES ($1, $2, $3, 1, true, 'Owner')`, w.App, w.Envs["production"], w.Org)
	wantRefusal(t, "a paused app", attempt(same), plxerr.PreconditionFailed, "")
	w.exec(`UPDATE ussd_settings SET paused = false`)

	w.agree(kenyanNumber, true)
	wantRefusal(t, "a country without a code", attempt(func(r *push.Request) { r.To = kenyanNumber }), plxerr.ShortCodeProviderMissing, "")
	w.exec(`UPDATE ussd_adapters SET profile = 'africastalking'`)
	err := attempt(same)
	if code, _ := plxerr.CodeOf(err); code != plxerr.AdapterCapabilityMissing {
		t.Errorf("a connection that cannot push: %v, want %s", err, plxerr.AdapterCapabilityMissing)
	}
	w.exec(`UPDATE ussd_adapters SET profile = 'simulator'`)

	for what, change := range map[string]func(*push.Request){
		"no idempotency key": func(r *push.Request) { r.IdempotencyKey = "" },
		"no page":            func(r *push.Request) { r.Page = "" },
		"a number that is none": func(r *push.Request) {
			r.To = "0" + ownNumber[4:]
		},
	} {
		wantRefusal(t, what, attempt(change), plxerr.InvalidFormat, "")
	}
	wantRefusal(t, "an unknown use", attempt(func(r *push.Request) { r.Use = "advertising" }), plxerr.InvalidEnumValue, "")

	none := w.service(func(o *push.Options) { o.Consents = nil })
	_, err = none.Send(w.ctx, nil, w.request("k"))
	wantRefusal(t, "a server that knows no consents", err, plxerr.PreconditionFailed, "")

	if n := w.text(storage.Tenant{OrganizationID: w.Org}, `SELECT count(*)::text FROM ussd_pushes`); n != "0" {
		t.Errorf("%s refused pushes were stored", n)
	}
	if err := attempt(same); err != nil {
		t.Errorf("a push that may go: %v", err)
	}
}

// Verifies: USSD-029.
func TestDailyLimitUnderConcurrency_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	most := int(w.limits.Get(limits.UssdPushPerNumberPerDay))
	var wg sync.WaitGroup
	errs := make([]error, 3*most)
	for i := range errs {
		wg.Go(func() { _, errs[i] = w.svc.Send(w.ctx, nil, w.request(fmt.Sprintf("k%d", i))) })
	}
	wg.Wait()
	sent := 0
	for _, err := range errs {
		if err == nil {
			sent++
			continue
		}
		wantRefusal(t, "a push over the limit", err, plxerr.PushNotAllowed, "dailyLimit")
	}
	if sent != most {
		t.Errorf("%d pushes at once were accepted, want %d", sent, most)
	}
	w.agree(otherNumber, true)
	r := w.request("other")
	r.To = otherNumber
	w.send(r)

	// The day of a push is over 24 hours after it.
	w.later(24*time.Hour - time.Second)
	_, err := w.svc.Send(w.ctx, nil, w.request("early"))
	wantRefusal(t, "a push within the day", err, plxerr.PushNotAllowed, "dailyLimit")
	w.later(time.Second)
	w.send(w.request("next day"))
}

// Verifies: USSD-029.
func TestPINWindow_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	pin := func() error {
		r := w.request(w.NewID(t))
		r.PIN = true
		_, err := w.svc.Send(w.ctx, nil, r)
		return err //nolint:wrapcheck // a test
	}
	outside := func(what string, err error) {
		t.Helper()
		wantRefusal(t, what, err, plxerr.PushNotAllowed, "pinWindow")
	}
	outside("a PIN without an action", pin())
	w.acted(otherNumber)
	outside("the action of somebody else", pin())
	w.acted(ownNumber)
	w.later(w.window - time.Second)
	if err := pin(); err != nil {
		t.Errorf("the last second of the window: %v", err)
	}
	w.later(time.Second)
	outside("the end of the window", pin())

	// A clock that runs ahead does not lengthen the window.
	w.later(time.Hour)
	w.acted(ownNumber)
	w.later(-time.Hour)
	ahead := w.request("ahead")
	ahead.PIN = true
	id := w.send(ahead)
	want := w.Now.Add(w.window).UTC().Format(time.RFC3339)
	if got := w.text(storage.Tenant{OrganizationID: w.Org}, `SELECT to_char(pin_until AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') FROM ussd_pushes WHERE id = $1`, id); got != want {
		t.Errorf("the PIN may be asked until %s, want %s", got, want)
	}

	setting, _ := settings.Lookup(settings.UssdPushPinWindowSeconds)
	maximum, ok := setting.Defaults.For(settings.Maximum)
	if !ok {
		t.Fatal("the registry has no such setting")
	}
	w.window = time.Duration(maximum.Int()) * time.Second
	outside("a PIN under the profile maximum", pin())
	without := w.service(func(o *push.Options) { o.PINWindow = nil })
	r := w.request("unknown")
	r.PIN = true
	_, err := without.Send(w.ctx, nil, r)
	outside("a server that does not know the setting", err)
}

// Verifies: USSD-029.
func TestReplay_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	ids := make([]string, 8)
	errs := make([]error, len(ids))
	var wg sync.WaitGroup
	for i := range ids {
		wg.Go(func() { ids[i], errs[i] = w.svc.Send(w.ctx, nil, w.request("transfer-1")) })
	}
	wg.Wait()
	for i := range ids {
		if errs[i] != nil || ids[i] != ids[0] {
			t.Errorf("repeat %d is another push: %v", i, errs[i])
		}
	}
	// It stays the same push after it was sent and when a new one could not go.
	w.pass()
	w.agree(ownNumber, false)
	if again := w.send(w.request("transfer-1")); again != ids[0] {
		t.Error("a repeat after the hand-over is another push")
	}
	w.agree(ownNumber, true)
	w.pass()
	if n := len(w.operator.Pushes()); n != 1 {
		t.Errorf("the person saw %d screens, want 1", n)
	}
	if n := len(w.Audit(t, audit.USSDPushQueued)); n != 1 {
		t.Errorf("%d audit entries, want 1", n)
	}

	for what, change := range map[string]func(*push.Request){
		"page": func(r *push.Request) { r.Page = "other" },
		"use":  func(r *push.Request) { r.Use = push.UseConfirmation },
		"PIN":  func(r *push.Request) { r.PIN = true },
	} {
		r := w.request("transfer-1")
		change(&r)
		_, err := w.svc.Send(w.ctx, nil, r)
		wantRefusal(t, "the key with another "+what, err, plxerr.IdempotencyConflict, "")
	}
	w.agree(otherNumber, true)
	r := w.request("transfer-1")
	r.To = otherNumber
	if w.send(r) == ids[0] {
		t.Error("the key of one person found the push of another")
	}
}

// Verifies: USSD-029.
func TestTenantIsolation_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	w.send(w.request("k"))
	w.acted(ownNumber)
	other := w.other()

	_, err := w.svc.GetSettings(w.ctx, other, w.App, "production")
	wantRefusal(t, "the settings of another organisation", err, plxerr.ResourceNotFound, "")
	_, err = w.svc.SetSettings(w.ctx, other, w.wanted(1, false, false, false))
	wantRefusal(t, "a change in another organisation", err, plxerr.ResourceNotFound, "")
	_, err = w.svc.List(w.ctx, other, w.App, "production", storage.Cursor{}, 10)
	wantRefusal(t, "the pushes of another organisation", err, plxerr.ResourceNotFound, "")
	_, err = w.svc.Prompt(w.ctx, other, w.prompt("k2"))
	wantRefusal(t, "a prompt in another organisation", err, plxerr.ResourceNotFound, "")
	r := w.request("k3")
	r.Organization = other.OrganizationID
	if _, err := w.svc.Send(w.ctx, nil, r); err == nil {
		t.Error("a push went out under another organisation")
	}

	for table, want := range map[string]string{"ussd_push_settings": "1", "ussd_push_actions": "1", "ussd_pushes": "1"} {
		count := `SELECT count(*)::text FROM ` + table
		if got := w.text(storage.Tenant{OrganizationID: w.Org}, count); got != want {
			t.Errorf("the organisation sees %s rows of %s, want %s", got, table, want)
		}
		if got := w.text(storage.Tenant{OrganizationID: other.OrganizationID}, count); got != "0" {
			t.Errorf("another organisation sees %s rows of %s", got, table)
		}
	}
	if n, err := w.svc.Sweep(w.ctx, other.OrganizationID); err != nil || n != 0 {
		t.Errorf("the sweep of another organisation deleted %d records, %v", n, err)
	}
}

// A confirmation needs an action of the same person in the same environment that
// the role has seen in the last five minutes, also where no push may ask for a
// PIN. Once it is queued, it may use the whole of its own time.
//
// Verifies: USSD-029.
func TestConfirmation_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.window = 0
	w.put(w.wanted(0, true, false, true))
	confirm := func(change func(*push.Prompt)) (string, error) {
		in := w.prompt(w.NewID(t))
		in.Use = push.UseConfirmation
		change(&in)
		return w.svc.Prompt(w.ctx, w.Owner, in) //nolint:wrapcheck // a test
	}
	same := func(*push.Prompt) {}
	refusal := func(what string) {
		t.Helper()
		_, err := confirm(same)
		wantRefusal(t, what, err, plxerr.PushNotAllowed, "noRecentAction")
	}
	refusal("a confirmation of nothing")
	w.acted(otherNumber)
	refusal("the action of somebody else")
	elsewhere := w.scope()
	elsewhere.Environment = w.Envs["development"]
	if err := w.svc.Acted(w.ctx, elsewhere, ownNumber); err != nil {
		t.Fatal(err)
	}
	refusal("an action in another environment")

	w.acted(ownNumber)
	_, err := confirm(func(p *push.Prompt) { p.Use = "" })
	wantRefusal(t, "a prompt, which is what a push without a use is", err, plxerr.PushNotAllowed, "off")
	_, err = confirm(func(p *push.Prompt) { p.PIN = true })
	wantRefusal(t, "a PIN in a confirmation where the window is zero", err, plxerr.PushNotAllowed, "pinWindow")

	// The sweep keeps the action although the PIN window is zero.
	w.later(5*time.Minute - time.Second)
	if _, err := w.svc.Sweep(w.ctx, w.Org); err != nil {
		t.Fatal(err)
	}
	id, err := confirm(same)
	if err != nil {
		t.Fatalf("a confirmation in the last second: %v", err)
	}
	w.later(time.Second)
	refusal("a confirmation five minutes after the action")

	w.later(4 * time.Minute)
	w.pass()
	w.wantRow(id, row{State: push.StateSent})
	if len(w.sessions.opened) != 1 {
		t.Fatalf("%d sessions opened, want 1", len(w.sessions.opened))
	}
	for _, o := range w.sessions.opened {
		if o.Number != ownNumber || o.Plugin != "notes" || o.Page != "home" || o.Params["amount"] != amount || !o.PINUntil.IsZero() {
			t.Error("the session that opened is not the one that was asked for")
		}
	}
	list, err := w.svc.List(w.ctx, w.Viewer, w.App, "production", storage.Cursor{}, 10)
	if err != nil || len(list) != 1 || list[0].Use != push.UseConfirmation {
		t.Errorf("the record does not say that it was a confirmation, %v", err)
	}
}

// Verifies: USSD-029.
func TestSendInTransaction_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.allOn()
	rolledBack := w.NewID(t)
	err := w.Tx(w.ctx, func(ctx context.Context, tx pgx.Tx) error {
		if _, err := w.svc.Send(ctx, tx, w.request("k")); err != nil {
			return err //nolint:wrapcheck // a test
		}
		return plxerr.New(plxerr.ResourceNotFound, "%s", rolledBack) //nolint:wrapcheck // a test
	})
	if code, _ := plxerr.CodeOf(err); code != plxerr.ResourceNotFound {
		t.Fatal(err)
	}
	if n := w.text(storage.Tenant{OrganizationID: w.Org}, `SELECT count(*)::text FROM ussd_pushes`); n != "0" {
		t.Errorf("%s pushes stayed after the caller's transaction was undone", n)
	}
}
