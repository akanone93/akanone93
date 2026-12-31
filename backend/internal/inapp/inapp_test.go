// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package inapp_test

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Verifies: USSD-028.
// The first time a session asks the answer is no and a request waits; the person
// sees what they were shown, signs it, and the same action is let through once.
func TestApproveInTheApp_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	if w.ask(nil) {
		t.Fatal("an action nobody approved was let through")
	}
	d := w.signedIn(hana)
	r := w.waiting(d, hana).Request
	if r == nil || string(r.Summary) != summary || r.DataSource != "core" || r.Operation != "transfer" ||
		len(r.Challenge) != 32 || !r.ExpiresAt.Equal(w.Now.Add(5*time.Minute)) {
		t.Fatal("the device is not shown what the person asked for")
	}
	if w.ask(nil) {
		t.Fatal("asking twice let the action through")
	}
	if again := w.waiting(d, hana).Request; again == nil || again.ID != r.ID {
		t.Error("asking again for the same action replaced its request")
	}
	w.approve(d)
	if out := w.waiting(d, hana); out.Request != nil || !out.Asked {
		t.Error("an answered request is still shown")
	}
	if !w.ask(nil) {
		t.Fatal("the approved action was refused")
	}
	if w.ask(nil) {
		t.Fatal("an approval was good for a second time")
	}

	for action, want := range map[audit.Action]int{audit.InAppRequested: 2, audit.InAppApproved: 1, audit.InAppUsed: 1, audit.InAppDeclined: 0} {
		rows := w.Audit(t, action)
		if len(rows) != want {
			t.Errorf("%s was recorded %d times, want %d", action, len(rows), want)
		}
		for _, row := range rows {
			if row.Detail != "transfer of core" {
				t.Errorf("%s records %q", action, row.Detail)
			}
		}
	}
	if rows := w.Audit(t, audit.InAppApproved); len(rows) != 1 || rows[0].TargetID != r.ID {
		t.Error("the approval is not recorded for its request")
	}
}

// Verifies: USSD-028.
// An approval is good for exactly what the person was shown, for them, and for
// their app; for anything else a new request takes its place.
func TestApprovalIsForOneAction_USSD_028(t *testing.T) {
	t.Parallel()
	for name, edit := range map[string]func(*inapp.Action){
		"another amount":      func(a *inapp.Action) { a.Summary = []byte(strings.Replace(summary, "100.00", "100.01", 1)) },
		"another payee":       func(a *inapp.Action) { a.Summary = []byte(strings.Replace(summary, "1000200030", "1000200031", 1)) },
		"another operation":   func(a *inapp.Action) { a.Operation = "withdraw" },
		"another data source": func(a *inapp.Action) { a.DataSource = "card" },
		"moved boundaries":    func(a *inapp.Action) { a.DataSource, a.Operation = "coret", "ransfer" },
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			w := newWorld(t)
			w.ask(nil)
			d := w.signedIn(hana)
			w.approve(d)
			if w.ask(edit) {
				t.Fatal("the approval was good for something else")
			}
			if w.ask(nil) {
				t.Error("the replaced approval was still good")
			}
		})
	}
	t.Run("another person", func(t *testing.T) {
		t.Parallel()
		w := newWorld(t)
		w.ask(nil)
		d := w.signedIn(hana)
		w.approve(d)
		if w.ask(func(a *inapp.Action) { a.Person = dawit }) {
			t.Error("the approval was good for another person")
		}
		if !w.ask(nil) {
			t.Error("the request of one person ended that of another")
		}
	})
	t.Run("another environment", func(t *testing.T) {
		t.Parallel()
		w := newWorld(t)
		w.ask(nil)
		d := w.signedIn(hana)
		w.approve(d)
		for key, id := range w.Envs {
			if id != w.env && w.ask(func(a *inapp.Action) { a.EnvironmentID = id }) {
				t.Errorf("the approval was good in %s", key)
			}
		}
	})
}

// Verifies: USSD-028.
// What names no person, no operation or shows nothing is refused, and nothing of
// it is kept.
func TestApprovedNeedsAWholeAction_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	for name, edit := range map[string]func(*inapp.Action){
		"no person":      func(a *inapp.Action) { a.Person = "" },
		"no data source": func(a *inapp.Action) { a.DataSource = "" },
		"no operation":   func(a *inapp.Action) { a.Operation = "" },
		"no summary":     func(a *inapp.Action) { a.Summary = nil },
	} {
		if w.ask(edit) {
			t.Errorf("%s was let through", name)
		}
	}
	if n := w.count(`SELECT count(*) FROM inapp_approvals`); n != 0 {
		t.Errorf("%d requests were kept", n)
	}
	for name, edit := range map[string]func(*inapp.Action){
		"the app": func(a *inapp.Action) { a.AppID = "app" }, "the environment": func(a *inapp.Action) { a.EnvironmentID = "env" },
	} {
		ok, err := w.svc.Approved(t.Context(), w.action(edit))
		if wantCode(t, name, err, plxerr.InvalidFormat); ok {
			t.Errorf("%s was let through", name)
		}
	}
}

// Verifies: USSD-028.
// Only the device of the person, at AL2, with an SCA key and not blocked, sees
// and answers a request; every other one learns nothing of it.
func TestWhoMayAnswer_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	mine := w.signedIn(hana)
	r := w.waiting(mine, hana).Request
	if r == nil {
		t.Fatal("nothing waits")
	}

	theirs := w.signedIn(dawit)
	if out := w.waiting(theirs, dawit); out.Request != nil || out.ProofRequired {
		t.Error("the device of another person is shown the request")
	}
	wantCode(t, "the device of another person answers",
		w.svc.Answer(t.Context(), theirs, tokenOf(theirs.DeviceID, dawit), r.ID, true, w.sign(theirs, r.Challenge, r.Summary)), plxerr.SCAChallengeInvalid)

	// Without a token, with that of another device, and with that of a person the
	// server has not seen signed in, the device is told to prove who it is.
	for name, token := range map[string]string{
		"no token": "", "the token of another device": tokenOf(mine.DeviceID, hana), "the token of another person": tokenOf(theirs.DeviceID, hana),
	} {
		out, err := w.svc.Open(t.Context(), theirs, token)
		if err != nil || !out.ProofRequired || out.Request != nil {
			t.Errorf("%s: the device is not asked to prove its person: %v", name, err)
		}
		wantCode(t, name, w.svc.Answer(t.Context(), theirs, token, r.ID, true, w.sign(theirs, r.Challenge, r.Summary)), plxerr.UserTokenInvalid)
	}

	refused := func(name string, d device.Identity, want plxerr.Code) {
		t.Helper()
		out, err := w.svc.Open(t.Context(), d, tokenOf(d.DeviceID, hana))
		wantCode(t, name+" opens", err, want)
		if out.Request != nil || out.Asked {
			t.Errorf("%s learns something", name)
		}
		if err := w.svc.Answer(t.Context(), d, tokenOf(d.DeviceID, hana), r.ID, true, make([]byte, 64)); err == nil {
			t.Errorf("%s answered", name)
		}
		wantCode(t, name+" signs in", w.svc.SignedIn(t.Context(), d, hana, w.Now.Add(time.Minute)), want)
	}
	for _, level := range []string{"AL0", "AL1", ""} {
		d := w.device("AL2")
		d.Assurance = level
		refused("a token at "+level, d, plxerr.AssuranceInsufficient)
	}
	fallen := w.signedIn(hana)
	w.exec(`UPDATE devices SET assurance_level = 'AL1' WHERE id = $1`, fallen.DeviceID)
	refused("a device that fell to AL1", fallen, plxerr.AssuranceInsufficient)
	blocked := w.signedIn(hana)
	w.exec(`UPDATE devices SET revoked_at = now() WHERE id = $1`, blocked.DeviceID)
	refused("a blocked device", blocked, plxerr.DeviceRevoked)
	bare := w.device("AL2")
	w.exec(`DELETE FROM device_sca_keys WHERE device_id = $1`, bare.DeviceID)
	refused("a device without an SCA key", bare, plxerr.PreconditionFailed)
	refused("an unknown device", func() device.Identity { d := mine; d.DeviceID = w.NewID(t); return d }(), plxerr.DeviceRevoked)
	w.ask(func(a *inapp.Action) { a.EnvironmentID = w.Envs["development"] })
	refused("a device of another environment", func() device.Identity { d := w.device("AL2"); d.EnvironmentID = w.Envs["development"]; return d }(), plxerr.DeviceRevoked)

	if again := w.waiting(mine, hana).Request; again == nil || again.ID != r.ID {
		t.Error("what others tried ended the request")
	}
}

// Verifies: USSD-028.
// The approval of a device that was blocked afterwards counts no more.
func TestApprovalOfABlockedDevice_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	d := w.signedIn(hana)
	w.approve(d)
	w.exec(`UPDATE devices SET revoked_at = now() WHERE id = $1`, d.DeviceID)
	if w.ask(nil) {
		t.Error("the approval of a blocked device was used")
	}
}

// Verifies: USSD-028.
// A signature that is not that of the device over this challenge and this summary
// approves nothing and ends the request.
func TestSignatures_USSD_028(t *testing.T) {
	t.Parallel()
	changed := []byte(strings.Replace(summary, "100.00", "1.00", 1))
	for name, make := range map[string]func(*world, device.Identity, *inapp.Request) []byte{
		"no signature": func(*world, device.Identity, *inapp.Request) []byte { return nil },
		"too long": func(w *world, d device.Identity, r *inapp.Request) []byte {
			return append(w.sign(d, r.Challenge, r.Summary), 0)
		},
		"another summary": func(w *world, d device.Identity, r *inapp.Request) []byte { return w.sign(d, r.Challenge, changed) },
		"another challenge": func(w *world, d device.Identity, r *inapp.Request) []byte {
			return w.sign(d, bytes.Repeat([]byte{7}, 32), r.Summary)
		},
		"another device": func(w *world, _ device.Identity, r *inapp.Request) []byte {
			return w.sign(w.device("AL2"), r.Challenge, r.Summary)
		},
		"swapped halves": func(w *world, d device.Identity, r *inapp.Request) []byte {
			s := w.sign(d, r.Challenge, r.Summary)
			return append(append([]byte{}, s[32:]...), s[:32]...)
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			w := newWorld(t)
			w.ask(nil)
			d := w.signedIn(hana)
			r := w.waiting(d, hana).Request
			token := tokenOf(d.DeviceID, hana)
			wantCode(t, name, w.svc.Answer(t.Context(), d, token, r.ID, true, make(w, d, r)), plxerr.SCASignatureInvalid)
			wantCode(t, "a second try", w.svc.Answer(t.Context(), d, token, r.ID, true, w.sign(d, r.Challenge, r.Summary)), plxerr.SCAChallengeInvalid)
			if w.ask(nil) {
				t.Error("the action was let through")
			}
			if rows := w.Audit(t, audit.InAppDeclined); len(rows) != 1 || rows[0].Detail != "transfer of core: the signature does not verify" {
				t.Errorf("recorded %v", rows)
			}
		})
	}
}

// Verifies: USSD-028.
// A signature of one request is of no use for the next one, even for the same
// action.
func TestReplayedSignature_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	d := w.signedIn(hana)
	token := tokenOf(d.DeviceID, hana)
	first := w.waiting(d, hana).Request
	signature := w.sign(d, first.Challenge, first.Summary)
	if err := w.svc.Answer(t.Context(), d, token, first.ID, true, signature); err != nil {
		t.Fatal(err)
	}
	wantCode(t, "the same answer again", w.svc.Answer(t.Context(), d, token, first.ID, true, signature), plxerr.SCAChallengeInvalid)
	if !w.ask(nil) || w.ask(nil) {
		t.Fatal("the approval was not good for exactly one time")
	}
	next := w.waiting(d, hana).Request
	if next == nil || next.ID == first.ID || bytes.Equal(next.Challenge, first.Challenge) {
		t.Fatal("the next request is not a new one")
	}
	wantCode(t, "the identifier of the first request", w.svc.Answer(t.Context(), d, token, first.ID, true, signature), plxerr.SCAChallengeInvalid)
	wantCode(t, "no identifier", w.svc.Answer(t.Context(), d, token, "x", true, signature), plxerr.SCAChallengeInvalid)
	wantCode(t, "the first signature", w.svc.Answer(t.Context(), d, token, next.ID, true, signature), plxerr.SCASignatureInvalid)
	if w.ask(nil) {
		t.Error("a replayed signature approved the action")
	}
}

// Verifies: USSD-028.
// A person can decline. The action is refused, and they are not asked for it again
// before the request would have ended.
func TestDecline_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	d := w.signedIn(hana)
	r := w.waiting(d, hana).Request
	if err := w.svc.Answer(t.Context(), d, tokenOf(d.DeviceID, hana), r.ID, false, nil); err != nil {
		t.Fatal(err)
	}
	if w.ask(nil) || w.waiting(d, hana).Request != nil {
		t.Error("a declined action is asked for again")
	}
	w.move(5 * time.Minute)
	if w.ask(nil) || w.waiting(d, hana).Request == nil {
		t.Error("the action cannot be asked for after the request ended")
	}
	if rows := w.Audit(t, audit.InAppDeclined); len(rows) != 1 || rows[0].Detail != "transfer of core" {
		t.Errorf("recorded %v", rows)
	}
}

// Verifies: USSD-028.
// A request and an approval end after sca.challengeLifetime, and the sweep deletes
// them.
func TestExpiry_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	d := w.signedIn(hana)
	r := w.waiting(d, hana).Request
	w.move(5 * time.Minute)
	if w.waiting(d, hana).Request != nil {
		t.Error("a request that ended is shown")
	}
	wantCode(t, "a late answer",
		w.svc.Answer(t.Context(), d, tokenOf(d.DeviceID, hana), r.ID, true, w.sign(d, r.Challenge, r.Summary)), plxerr.SCAChallengeInvalid)

	w.ask(nil)
	w.approve(d)
	w.move(5 * time.Minute)
	if w.ask(nil) {
		t.Error("an approval that ended was used")
	}
	w.move(5 * time.Minute)
	if n, err := (inapp.Sweeper{DB: w.DB, Now: w.Clock}).Sweep(t.Context(), w.Org); err != nil || n != 1 {
		t.Errorf("the sweep deleted %d requests: %v", n, err)
	}
	w.move(91 * 24 * time.Hour)
	if n, err := (inapp.Sweeper{DB: w.DB, Now: w.Clock}).Sweep(t.Context(), w.Org); err != nil || n != 1 {
		t.Errorf("the sweep forgot %d devices: %v", n, err)
	}
	if n := w.count(`SELECT count(*) FROM inapp_approval_apps`); n != 0 {
		t.Error("the app that asks no more is still kept")
	}
	if out, err := w.svc.Open(t.Context(), d, ""); err != nil || out.Asked {
		t.Errorf("the devices of an app that asks no more are told to ask: %v", err)
	}
}

// Verifies: USSD-028.
// Of two sessions that use an approval at once, one is let through.
func TestTwoAtOnce_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	d := w.signedIn(hana)
	r := w.waiting(d, hana).Request
	const at = 8
	together := func(f func() bool) int32 {
		var wg sync.WaitGroup
		var n atomic.Int32
		for range at {
			wg.Go(func() {
				if f() {
					n.Add(1)
				}
			})
		}
		wg.Wait()
		return n.Load()
	}
	signature := w.sign(d, r.Challenge, r.Summary)
	if n := together(func() bool {
		return w.svc.Answer(t.Context(), d, tokenOf(d.DeviceID, hana), r.ID, true, signature) == nil
	}); n != 1 {
		t.Errorf("%d answers were taken", n)
	}
	if n := together(func() bool {
		ok, err := w.svc.Approved(t.Context(), w.action(nil))
		return ok && err == nil
	}); n != 1 {
		t.Errorf("%d sessions were let through", n)
	}
	if rows := w.Audit(t, audit.InAppUsed); len(rows) != 1 {
		t.Errorf("the use was recorded %d times", len(rows))
	}
}

// Verifies: USSD-028.
// A person who signs out is shown nothing, whatever tokens the device still has,
// and the next person on the device sees only their own.
func TestSignOut_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	d := w.signedIn(hana)
	r := w.waiting(d, hana).Request
	if err := w.svc.SignedOut(t.Context(), d); err != nil {
		t.Fatal(err)
	}
	if out := w.waiting(d, hana); !out.ProofRequired || out.Request != nil {
		t.Error("a device nobody is signed in on is shown the request")
	}
	wantCode(t, "a signed-out person answers",
		w.svc.Answer(t.Context(), d, tokenOf(d.DeviceID, hana), r.ID, true, w.sign(d, r.Challenge, r.Summary)), plxerr.UserTokenInvalid)
	w.signIn(d, dawit)
	if out := w.waiting(d, dawit); out.ProofRequired || out.Request != nil {
		t.Error("the next person is shown the request of the one before")
	}
	if out := w.waiting(d, hana); !out.ProofRequired {
		t.Error("the token of the person before is still good")
	}
	w.signIn(d, hana)
	w.move(4 * time.Minute)
	w.ask(func(a *inapp.Action) { a.Operation = "withdraw" })
	w.move(6 * time.Minute)
	if out := w.waiting(d, hana); !out.ProofRequired {
		t.Error("the proof did not end with the token it came from")
	}
	wantCode(t, "a token without a person", w.svc.SignedIn(t.Context(), d, "", w.Now.Add(time.Minute)), plxerr.UserTokenInvalid)
}

// Verifies: USSD-028.
// Nothing is kept of the devices of an app that asks for no approvals, and they
// are told that there is nothing to ask for.
func TestOffUntilAsked_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	for _, level := range []string{"AL0", "AL2"} {
		d := w.device(level)
		if out := w.waiting(d, hana); out.Asked || out.ProofRequired || out.Request != nil {
			t.Error("the device of an app that never asked has something to do")
		}
		wantCode(t, "signing in", w.svc.SignedIn(t.Context(), d, hana, w.Now.Add(time.Minute)), plxerr.PreconditionFailed)
	}
	if n := w.count(`SELECT count(*) FROM device_end_users`); n != 0 {
		t.Errorf("%d devices are linked to a person", n)
	}
	w.exec(`DELETE FROM text_channel_keys`)
	if ok, err := w.svc.Approved(t.Context(), w.action(nil)); ok || err == nil {
		t.Error("an app without a text-channel key was answered")
	}
}

// Verifies: USSD-028.
// The devices of the person that can answer are notified, once in the lifetime of
// a request, whatever is asked for in the meantime.
func TestNotification_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	if len(w.sent) != 0 {
		t.Error("somebody was notified though no device is linked to the person")
	}
	d := w.signedIn(hana)
	w.signedIn(dawit)
	blocked := w.signedIn(hana)
	w.exec(`UPDATE devices SET revoked_at = now() WHERE id = $1`, blocked.DeviceID)
	fallen := w.signedIn(hana)
	w.exec(`UPDATE devices SET assurance_level = 'AL1' WHERE id = $1`, fallen.DeviceID)

	for i := range 3 {
		w.ask(func(a *inapp.Action) { a.Operation = fmt.Sprintf("op-%d", i) })
	}
	w.move(5*time.Minute - time.Second)
	w.ask(nil)
	if len(w.sent) != 1 || len(w.sent[0]) != 1 || w.sent[0][0] != d.DeviceID {
		t.Errorf("%d notifications were sent, want one to the one device that can answer", len(w.sent))
	}
	w.move(time.Second)
	w.ask(func(a *inapp.Action) { a.Operation = "withdraw" })
	if len(w.sent) != 2 {
		t.Errorf("%d notifications were sent after the lifetime of a request, want 2", len(w.sent))
	}
}

// Verifies: USSD-028, SEC-092.
// Neither the identifier of the person nor what they pay is stored as it is, or
// printed; another organisation reads nothing.
func TestNothingInTheClear_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ask(nil)
	d := w.signedIn(hana)
	r := w.waiting(d, hana).Request
	for table, column := range map[string]string{"inapp_approvals": "sealed", "device_end_users": "person_hash"} {
		if n := w.count(`SELECT count(*) FROM ` + table + ` WHERE length(` + column + `) > 0`); n != 1 {
			t.Errorf("%s has %d rows", table, n)
		}
		for _, clear := range []string{hana, "1000200030", "100.00"} {
			if n := w.count(`SELECT count(*) FROM `+table+` x WHERE position(convert_to($1, 'UTF8') IN `+column+`) > 0 OR x::text LIKE '%' || $1 || '%'`, clear); n != 0 {
				t.Errorf("%s holds a value in the clear", table)
			}
		}
	}
	for _, v := range []any{w.action(nil), *r, r} {
		raw, err := json.Marshal(v)
		if err != nil {
			t.Fatal(err)
		}
		if out := fmt.Sprintf("%v %+v %#v %s", v, v, v, raw); strings.Contains(out, hana) || strings.Contains(out, "1000200030") {
			t.Errorf("%T prints what it holds", v)
		}
	}
	for _, table := range []string{"inapp_approvals", "device_end_users", "inapp_approval_apps"} {
		var n int
		if err := w.DB.InTx(t.Context(), storage.Tenant{OrganizationID: w.NewID(t)}, func(ctx context.Context, tx pgx.Tx) error {
			return tx.QueryRow(ctx, `SELECT count(*) FROM `+table).Scan(&n) //nolint:wrapcheck // a test
		}); err != nil || n != 0 {
			t.Errorf("another organisation reads %d rows of %s: %v", n, table, err)
		}
	}
	stranger := d
	stranger.OrganizationID = w.NewID(t)
	if out, err := w.svc.Open(t.Context(), stranger, tokenOf(d.DeviceID, hana)); err == nil && out.Request != nil {
		t.Error("a device of another organisation is shown the request")
	}
	other := w.action(nil)
	other.OrganizationID = stranger.OrganizationID
	if ok, err := w.svc.Approved(t.Context(), other); ok || err == nil {
		t.Error("another organisation asked for the app")
	}
	if err := w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		one, err := inapp.PersonHash(ctx, dbgen.New(tx), w.Signer, w.App, hana)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		var kept []byte
		if err := tx.QueryRow(ctx, `SELECT person_hash FROM device_end_users`).Scan(&kept); err != nil {
			return err //nolint:wrapcheck // a test
		}
		if !bytes.Equal(one, kept) {
			t.Error("PersonHash is not the hash the person is kept as")
		}
		return nil
	}); err != nil {
		t.Fatal(err)
	}
}

func TestNew_Requires(t *testing.T) {
	t.Parallel()
	if _, err := inapp.New(inapp.Options{}); err == nil {
		t.Error("a service without a database was built")
	}
}
