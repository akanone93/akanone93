// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push_test

import (
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// Verifies: USSD-029.
func TestApprovalOnlyToOpen_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	set := func(in push.Settings) push.Changed {
		t.Helper()
		out, err := w.svc.SetSettings(w.ctx, w.Owner, in)
		if err != nil {
			t.Fatal(err)
		}
		return out
	}
	// waits changes the settings, and expects that nothing happens before
	// somebody else approves.
	waits := func(what string, in push.Settings, have push.Settings) push.Settings {
		t.Helper()
		first := set(in)
		if first.PendingApproval == "" || first.Settings != have {
			t.Fatalf("%s took effect without an approval", what)
		}
		if again := set(in); again.PendingApproval != first.PendingApproval {
			t.Errorf("%s: a repeated request asks for another approval", what)
		}
		if now, err := w.svc.GetSettings(w.ctx, w.Viewer, w.App, "production"); err != nil || now != have {
			t.Errorf("%s: the settings changed while the change waits: %v", what, err)
		}
		w.approve(first.PendingApproval)
		out := set(in)
		if out.PendingApproval != "" || out.Settings.Version != in.Version+1 {
			t.Fatalf("%s is approved and still waits", what)
		}
		return out.Settings
	}
	// immediate changes the settings, and expects that it needs nobody.
	immediate := func(what string, in push.Settings) push.Settings {
		t.Helper()
		out := set(in)
		if out.PendingApproval != "" {
			t.Fatalf("%s waits for an approval", what)
		}
		return out.Settings
	}

	now, err := w.svc.GetSettings(w.ctx, w.Viewer, w.App, "production")
	if err != nil || now.Confirmation || now.ServerPrompt || now.PINInPush || now.Version != 0 {
		t.Fatalf("without settings not every use is off: %v", err)
	}
	now = immediate("a name and quiet hours alone", w.wanted(0, false, false, false))
	now = waits("a confirmation", w.wanted(now.Version, true, false, false), now)
	now = waits("a prompt of the server", w.wanted(now.Version, true, true, false), now)
	now = waits("a PIN in a push", w.wanted(now.Version, true, true, true), now)

	renamed := w.wanted(now.Version, true, true, true)
	renamed.RegisteredName = "Other Bank"
	now = waits("another name while a use is on", renamed, now)
	shorter := renamed
	shorter.Version, shorter.QuietHours.Start = now.Version, "23:00"
	now = waits("shorter quiet hours while a use is on", shorter, now)

	off := shorter
	off.Version, off.PINInPush = now.Version, false
	now = immediate("switching the PIN off", off)
	off.Version, off.Confirmation, off.ServerPrompt = now.Version, false, false
	now = immediate("switching the rest off", off)

	// An approval is used up: the same use needs a new one.
	now = waits("a confirmation again", w.wanted(now.Version, true, false, false), now)
	if got := len(w.Audit(t, audit.USSDPushSettingsSet)); int64(got) != now.Version {
		t.Errorf("%d audit entries for %d changes", got, now.Version)
	}
}

// Verifies: USSD-029.
func TestWhoChangesSettings_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	on := w.wanted(0, true, false, false)
	_, err := w.svc.SetSettings(w.ctx, w.Viewer, on)
	wantRefusal(t, "a change by a viewer", err, plxerr.PermissionDenied, "")
	for name, in := range map[string]push.Settings{"on": on, "off": w.wanted(0, false, false, false)} {
		_, err = w.svc.SetSettings(w.ctx, w.stale(), in)
		wantRefusal(t, "switching "+name+" without a step-up", err, plxerr.StepUpRequired, "")
	}
	none := w.service(func(o *push.Options) { o.Approvals = nil })
	_, err = none.SetSettings(w.ctx, w.Owner, on)
	wantRefusal(t, "a server without an approval engine", err, plxerr.PreconditionFailed, "")

	w.put(on)
	_, err = w.svc.SetSettings(w.ctx, w.Owner, w.wanted(0, false, false, false))
	wantRefusal(t, "a change of settings that changed since", err, plxerr.RevisionConflict, "")
	unknown := w.wanted(0, false, false, false)
	unknown.Environment = "nowhere"
	_, err = w.svc.SetSettings(w.ctx, w.Owner, unknown)
	wantRefusal(t, "an unknown environment", err, plxerr.ResourceNotFound, "")

	entries := w.Audit(t, audit.USSDPushSettingsSet)
	if len(entries) != 1 || entries[0].TargetID != w.App || !strings.Contains(entries[0].Detail, "confirmation on") {
		t.Errorf("the audit log has %d entries, want one that says what is on", len(entries))
	}
}
