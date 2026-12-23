// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession_test

import (
	"context"
	"crypto/sha256"
	"fmt"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// iconPatch puts an icon on the calculator page, or changes its name when
// it is there: the draft then names the font made for that icon alone.
func iconPatch(op, path string, value any) devsession.DocumentPatch {
	return devsession.DocumentPatch{Path: calculator, Ops: []document.Op{{Op: op, Path: path, Value: value}}}
}

// fontOf is the hash of the font a push fixture's compilation makes for one
// icon.
func fontOf(name string) []byte {
	sum := sha256.Sum256(fmt.Appendf(nil, "font %s %v", icons.Material, []string{name}))
	return sum[:]
}

// named lists the files recorded for a session.
func (f *pushFixture) named(t *testing.T, sessionID string) [][]byte {
	t.Helper()
	var out [][]byte
	err := f.Tx(context.Background(), func(ctx context.Context, tx pgx.Tx) error {
		rows, err := tx.Query(ctx, `SELECT sha256 FROM dev_session_assets WHERE session_id = $1 ORDER BY sha256`, storage.MustUUID(sessionID))
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		out, err = pgx.CollectRows(rows, pgx.RowTo[[]byte])
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// Verifies: DEV-010, AST-001, DEV-021, SEC-021.
// A dev session's files go only to a device paired with the session under
// the key it proves, only while the session is live, only from the draft
// pushed last, and from every replica (ADR-0117). A device that left the
// session, one with another key, one of another app, environment or
// organisation and one paired with no session get none.
func TestDeviceAsset_DEV_010_AST_001(t *testing.T) {
	f := newPushFixture(t, 0)
	replica, err := devsession.New(f.opts)
	if err != nil {
		t.Fatal(err)
	}
	s, _ := f.open(t)
	f.pairDevices(t, s, 2)
	first, second := f.device("device-0", "jkt-0"), f.device("device-1", "jkt-1")
	expect := func(when string, d devsession.Caller, sum []byte, want bool) {
		t.Helper()
		for name, svc := range map[string]*devsession.Service{"the pushing replica": f.svc, "another replica": replica} {
			if got, err := svc.DeviceAsset(context.Background(), d, sum); err != nil || got != want {
				t.Errorf("%s, on %s: %v (%v), want %v", when, name, got, err, want)
			}
		}
	}
	expect("before any push", first, fontOf("notifications"), false)

	icon := map[string]any{
		"id": "01a0c450-6c00-7000-8000-0000000000ab", "type": "Icon",
		"props": map[string]any{"icon": map[string]any{"name": "notifications"}}, "semantics": map[string]any{"decorative": true},
	}
	if out, err := f.push(s, iconPatch("add", "/root/slots/body/slots/child/children/0", icon)); err != nil {
		t.Fatalf("push: %v %v", err, out.Diagnostics)
	}
	files := f.named(t, s.ID)
	if len(files) < 2 {
		t.Fatalf("the draft names %d files, want its images and its icon font", len(files))
	}
	for _, sum := range files {
		expect("a file of the draft", first, sum, true)
		expect("a file of the draft", second, sum, true)
	}
	font := fontOf("notifications")
	expect("the icon font", first, font, true)
	expect("a file of no draft", first, fontOf("star"), false)

	// Who asks counts as much as what is asked for.
	for name, change := range map[string]func(*devsession.Caller){
		"another device's key":   func(d *devsession.Caller) { d.Thumbprint = "jkt-1" },
		"no proven key":          func(d *devsession.Caller) { d.Thumbprint = "" },
		"a device not paired":    func(d *devsession.Caller) { d.DeviceID = "device-9" },
		"another app":            func(d *devsession.Caller) { d.AppID = "01890000-0000-7000-8000-0000000000aa" },
		"another environment":    func(d *devsession.Caller) { d.EnvironmentID = f.Envs["production"] },
		"another organisation":   func(d *devsession.Caller) { d.OrganizationID = "01890000-0000-7000-8000-0000000000bb" },
		"no organisation at all": func(d *devsession.Caller) { d.OrganizationID = "" },
	} {
		d := first
		change(&d)
		expect(name, d, font, false)
	}

	// The next push replaces what the draft names.
	if out, err := f.push(s, iconPatch("replace", "/root/slots/body/slots/child/children/0/props/icon", map[string]any{"name": "star"})); err != nil {
		t.Fatalf("push: %v %v", err, out.Diagnostics)
	}
	expect("the font of the draft before", first, font, false)
	expect("the font of the draft now", first, fontOf("star"), true)
	font = fontOf("star")

	// A push that is refused changes nothing.
	if _, err := f.push(s, iconPatch("replace", "/root/slots/body/slots/child/children/0/type", "Nonsense")); err == nil {
		t.Fatal("a draft that does not compile was pushed")
	}
	expect("after a refused push", first, font, true)

	// A device that left the session, or pairs again under another key.
	err = f.Tx(context.Background(), func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `UPDATE dev_session_devices SET revoked_at = now() WHERE device_id = 'device-1'`)
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		t.Fatal(err)
	}
	expect("a device that left the session", second, font, false)
	expect("the device that stayed", first, font, true)
	p, err := f.svc.GetPairing(context.Background(), f.Developer, s.ID)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.pair(f.device("device-0", "jkt-new"), p.Token); err != nil {
		t.Fatal(err)
	}
	expect("the key of the earlier pairing", first, font, false)
	first = f.device("device-0", "jkt-new")
	expect("the key of the pairing in force", first, font, true)

	if _, err := f.svc.EndSession(context.Background(), f.Developer, s.ID); err != nil {
		t.Fatal(err)
	}
	expect("after the session ended", first, font, false)
}

// Verifies: DEV-010, AST-001.
// A session nobody used for its idle time is not live, though nobody ended
// it: its files stop with it.
func TestDeviceAsset_IdleSession_DEV_010(t *testing.T) {
	f := newPushFixture(t, 0)
	s, _ := f.open(t)
	f.pairDevices(t, s, 1)
	if out, err := f.push(s, iconPatch("add", "/x-note", "one")); err != nil {
		t.Fatalf("push: %v %v", err, out.Diagnostics)
	}
	files, d := f.named(t, s.ID), f.device("device-0", "jkt-0")
	if len(files) == 0 {
		t.Fatal("the draft names no file")
	}
	if ok, err := f.svc.DeviceAsset(context.Background(), d, files[0]); err != nil || !ok {
		t.Fatalf("while the session is live: %v %v", ok, err)
	}
	f.Now = f.Now.Add(25 * time.Hour)
	if ok, err := f.svc.DeviceAsset(context.Background(), d, files[0]); err != nil || ok {
		t.Errorf("a day later: %v %v", ok, err)
	}
}
