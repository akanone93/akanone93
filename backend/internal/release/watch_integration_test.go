// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"bytes"
	"context"
	"crypto/ed25519"
	"slices"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// stopFixture is a control fixture whose environment has a stop key.
type stopFixture struct {
	*controlFixture
	private ed25519.PrivateKey
	key     string
}

func newStopFixture(t *testing.T) *stopFixture {
	t.Helper()
	f := &stopFixture{controlFixture: newControlFixture(t, true), private: ed25519.NewKeyFromSeed(bytes.Repeat([]byte{7}, 32))}
	k, err := f.rel.RegisterStopKey(context.Background(), f.owner, f.app, f.prod, "owner", f.private.Public().(ed25519.PublicKey))
	if err != nil {
		t.Fatalf("RegisterStopKey: %v", err)
	}
	f.key = k.ID
	return f
}

// order signs a stop order; change may replace members of it.
func (f *stopFixture) order(t *testing.T, scope, target string, at time.Time, change map[string]any) (raw, signature []byte) {
	t.Helper()
	o := map[string]any{
		"type": "plux.stop.v1", "organization": f.org, "app": f.app, "environment": f.prod, "key": f.key,
		"scope": scope, "target": target, "issued_at": at.UTC().Format(time.RFC3339Nano),
	}
	for k, v := range change {
		o[k] = v
	}
	raw, err := jcs.Marshal(o)
	if err != nil {
		t.Fatal(err)
	}
	return raw, ed25519.Sign(f.private, raw)
}

// Verifies: SEC-146.
// The owner's signed order stops a plugin and then the whole app without a
// session, while the environment's switches stay with the platform's people.
func TestStopOrderStops_SEC_146(t *testing.T) {
	t.Parallel()
	f := newStopFixture(t)
	ctx := context.Background()
	raw, sig := f.order(t, "plugin", "loans", f.now, nil)
	channels, err := f.rel.SubmitStopOrder(ctx, raw, sig)
	if err != nil || !slices.Contains(channels, "production") {
		t.Fatalf("stop a plugin: %v %v", channels, err)
	}
	state, err := f.rel.ControlDocument(ctx, f.owner, f.ref)
	if want := (controldoc.KillSwitch{Scope: controldoc.ScopePlugin, Target: "loans"}); err != nil || !slices.Contains(state.KillSwitches, want) {
		t.Fatalf("the plugin runs on: %+v %v", state.KillSwitches, err)
	}
	if _, err := f.rel.SubmitStopOrder(ctx, raw, sig); code(err) != plxerr.PreconditionFailed {
		t.Errorf("the same order again: %v", err)
	}
	raw, sig = f.order(t, "app", "", f.now.Add(time.Second), nil)
	if _, err := f.rel.SubmitStopOrder(ctx, raw, sig); err != nil {
		t.Fatalf("stop the app: %v", err)
	}
	c, err := f.rel.GetControl(ctx, f.owner, f.app, f.prod, "")
	if err != nil || !c.AppKillSwitch {
		t.Errorf("the app runs on: %+v %v", c, err)
	}
}

// Verifies: SEC-146.
// Everything but a fresh order of a registered key for its own environment
// is refused and changes nothing.
func TestStopOrderRefusals_SEC_146(t *testing.T) {
	t.Parallel()
	f := newStopFixture(t)
	ctx := context.Background()
	other := ed25519.NewKeyFromSeed(bytes.Repeat([]byte{8}, 32))
	const unknown = "018f0000-0000-7000-8000-000000000000"
	for name, tc := range map[string]struct {
		scope, target string
		at            time.Time
		change        map[string]any
		tamper        func(raw, sig []byte) ([]byte, []byte)
		code          plxerr.Code
	}{
		"another key":          {"app", "", f.now, nil, func(raw, _ []byte) ([]byte, []byte) { return raw, ed25519.Sign(other, raw) }, plxerr.PermissionDenied},
		"no signature":         {"app", "", f.now, nil, func(raw, _ []byte) ([]byte, []byte) { return raw, nil }, plxerr.PermissionDenied},
		"unknown key":          {"app", "", f.now, map[string]any{"key": unknown}, nil, plxerr.PermissionDenied},
		"another environment":  {"app", "", f.now, map[string]any{"environment": f.envs["staging"].ID}, nil, plxerr.PermissionDenied},
		"no such environment":  {"app", "", f.now, map[string]any{"environment": unknown}, nil, plxerr.PermissionDenied},
		"no such organisation": {"app", "", f.now, map[string]any{"organization": unknown}, nil, plxerr.PermissionDenied},
		"too old":              {"app", "", f.now.Add(-6 * time.Minute), nil, nil, plxerr.InvalidFormat},
		"from the future":      {"app", "", f.now.Add(2 * time.Minute), nil, nil, plxerr.InvalidFormat},
		"a start":              {"app", "", f.now, map[string]any{"type": "plux.start.v1"}, nil, plxerr.InvalidFormat},
		"an unknown scope":     {"page", "loans", f.now, nil, nil, plxerr.InvalidFormat},
		"a further member":     {"app", "", f.now, map[string]any{"off": "false"}, nil, plxerr.InvalidFormat},
		"spaces":               {"app", "", f.now, nil, func(raw, _ []byte) ([]byte, []byte) { raw = append(raw, ' '); return raw, ed25519.Sign(f.private, raw) }, plxerr.InvalidFormat},
	} {
		raw, sig := f.order(t, tc.scope, tc.target, tc.at, tc.change)
		if tc.tamper != nil {
			raw, sig = tc.tamper(raw, sig)
		}
		if _, err := f.rel.SubmitStopOrder(ctx, raw, sig); code(err) != tc.code {
			t.Errorf("%s: %v, want %v", name, err, tc.code)
		}
	}
	if err := f.rel.RevokeStopKey(ctx, f.owner, f.app, f.prod, f.key); err != nil {
		t.Fatal(err)
	}
	raw, sig := f.order(t, "app", "", f.now, nil)
	if _, err := f.rel.SubmitStopOrder(ctx, raw, sig); code(err) != plxerr.PermissionDenied {
		t.Errorf("a revoked key: %v", err)
	}
	if c, err := f.rel.GetControl(ctx, f.owner, f.app, f.prod, ""); err != nil || c.AppKillSwitch {
		t.Errorf("a refused order stopped the app: %+v %v", c, err)
	}
}

// Verifies: SEC-145.
// A watch with only watch.read sees each release that was signed, as
// devices get it, and can do nothing else.
func TestWatchSeesReleases_SEC_145(t *testing.T) {
	t.Parallel()
	f := newControlFixture(t, true)
	ctx := context.Background()
	watch := auth.Principal{
		Identity:       auth.Identity{Kind: auth.KindToken, ID: "watch", Display: "Watch"},
		OrganizationID: f.org, Permissions: []auth.Permission{auth.WatchRead},
	}
	f.switchPlugin(t, "loans")
	f.run(t)
	records, controls, _, err := f.rel.WatchRecords(ctx, watch, f.app, f.prod, "")
	if err != nil || len(records) == 0 || len(controls) == 0 {
		t.Fatalf("WatchRecords: %d records, %d controls, %v", len(records), len(controls), err)
	}
	last := records[len(records)-1]
	if len(last.Signed) == 0 || len(last.Signatures) == 0 || last.ReleaseSequence == 0 {
		t.Errorf("record %+v", last)
	}
	// What was signed just now comes again, so that a late commit is not missed.
	if again, _, _, err := f.rel.WatchRecords(ctx, watch, f.app, f.prod, last.ID); err != nil || len(again) == 0 {
		t.Errorf("after the last: %d, %v", len(again), err)
	}
	f.now = f.now.Add(time.Hour)
	if later, _, _, err := f.rel.WatchRecords(ctx, watch, f.app, f.prod, last.ID); err != nil || len(later) != 0 {
		t.Errorf("an hour later: %d, %v", len(later), err)
	}
	if _, err := f.rel.SetKillSwitch(ctx, watch, f.ref, controldoc.KillSwitch{Scope: controldoc.ScopePlugin, Target: "loans"}); code(err) != plxerr.PermissionDenied {
		t.Errorf("the watch switched something: %v", err)
	}
	if _, _, _, err := f.rel.WatchRecords(ctx, f.viewer, f.app, f.prod, ""); code(err) != plxerr.PermissionDenied {
		t.Errorf("a viewer reads the records: %v", err)
	}
}
