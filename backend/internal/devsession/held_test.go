// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession

import (
	"encoding/json"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
)

// bundleOf is a bundle frame whose manifest names an app bundle and a
// plugin's, number after number, carrying the sections given.
func bundleOf(t *testing.T, number uint64, sections ...string) *pluxv1.DevServerFrame {
	t.Helper()
	signed, err := json.Marshal(release.SignedManifest{
		ReleaseSequence: int64(number), //nolint:gosec // a small number
		AppBundle:       release.SignedBundle{Hash: "sha256:app"},
		Plugins:         []release.SignedPlugin{{Key: "p", SignedBundle: release.SignedBundle{Hash: "sha256:p"}}},
	})
	if err != nil {
		t.Fatal(err)
	}
	manifest, err := json.Marshal(map[string]any{"signed": signed, "signatures": []any{}})
	if err != nil {
		t.Fatal(err)
	}
	b := &pluxv1.DevBundleFrame{BundleSequence: number, Manifest: manifest, Sections: map[string][]byte{}}
	for _, s := range sections {
		b.Sections["sha256:"+s] = []byte(s)
	}
	return &pluxv1.DevServerFrame{Payload: &pluxv1.DevServerFrame_Bundle{Bundle: b}}
}

func hotApply(f *pluxv1.DevServerFrame, pages ...string) *pluxv1.DevEvent {
	return &pluxv1.DevEvent{Payload: &pluxv1.DevEvent_HotApply{HotApply: &pluxv1.HotApplyEvent{
		BundleSha256: digestOf(f.GetBundle().GetManifest()), PagesApplied: pages,
	}}}
}

func failure(code plxerr.Code) *pluxv1.DevEvent {
	return &pluxv1.DevEvent{Payload: &pluxv1.DevEvent_Error{Error: &pluxv1.ErrorEvent{Error: &pluxv1.DevError{Code: code.String()}}}}
}

// report relays a device's event on a replica.
func report(t *testing.T, r *room, l *link, seq uint64, ev *pluxv1.DevEvent) {
	t.Helper()
	ev.Sequence = seq
	if err := r.publish("d1", l, ev); err != nil {
		t.Fatal(err)
	}
}

// Verifies: DEV-010, DEV-021.
// What a device holds is known on every replica from the session's logs. A
// refusal, a restart, a dropped event and a frame of another replica each
// end what a replica may count on; an applied set, an error later on and the
// server's own events do not.
func TestStandingOfADevice_DEV_021(t *testing.T) {
	for name, c := range map[string]struct {
		since func(t *testing.T, a, b *Hub, r *room, l *link, sent *pluxv1.DevServerFrame)
		holds bool
	}{
		"applied": {func(t *testing.T, _, _ *Hub, r *room, l *link, sent *pluxv1.DevServerFrame) {
			report(t, r, l, 1, hotApply(sent, "page"))
			report(t, r, l, 2, failure(plxerr.SyncFailed))
		}, true},
		"applied without a page, an error later": {func(t *testing.T, _, _ *Hub, r *room, l *link, sent *pluxv1.DevServerFrame) {
			report(t, r, l, 1, hotApply(sent))
			report(t, r, l, 2, &pluxv1.DevEvent{Payload: &pluxv1.DevEvent_Log{Log: &pluxv1.LogEvent{Message: "m"}}})
			report(t, r, l, 3, failure(plxerr.SyncFailed))
		}, true},
		"refused": {func(t *testing.T, _, _ *Hub, r *room, l *link, sent *pluxv1.DevServerFrame) {
			report(t, r, l, 1, hotApply(sent))
			// The socket drops between the two events of the answer.
			if err := r.connection("d1", "s1", pluxv1.DevConnectionState_DEV_CONNECTION_STATE_DISCONNECTED, "", time.Now()); err != nil {
				t.Fatal(err)
			}
			report(t, r, l, 2, failure(plxerr.UnsupportedRequiredFeature))
		}, false},
		"events dropped": {func(t *testing.T, _, _ *Hub, r *room, l *link, _ *pluxv1.DevServerFrame) {
			if err := r.refuse("d1", l, 1, pluxv1.DevDropReason_DEV_DROP_REASON_EVENT_TOO_LARGE); err != nil {
				t.Fatal(err)
			}
		}, false},
		"restarted": {func(t *testing.T, _, _ *Hub, r *room, l *link, _ *pluxv1.DevServerFrame) {
			if err := r.hello("d1", l, &pluxv1.DevDeviceHello{}); err != nil {
				t.Fatal(err)
			}
		}, false},
		"another replica's frame": {func(t *testing.T, _, b *Hub, _ *room, _ *link, _ *pluxv1.DevServerFrame) {
			if err := b.Deliver("s", "d1", bundleOf(t, 2, "app", "p")); err != nil {
				t.Fatal(err)
			}
		}, false},
	} {
		t.Run(name, func(t *testing.T) {
			a, b, _ := replicas(t)
			r, l := socketOn(t, b, "d1", 0)
			sent := bundleOf(t, 1, "app", "p")
			if err := a.Deliver("s", "d1", sent); err != nil {
				t.Fatal(err)
			}
			pusher := a.room("s", nil)
			if err := pusher.catchUp(); err != nil {
				t.Fatal(err)
			}
			held := heldBundles{refs: map[string]bool{"sha256:app": true}, manifest: digestOf(sent.GetBundle().GetManifest()), doubts: pusher.standing("d1").doubts}
			if held.at(pusher.standing("d1")) == nil {
				t.Fatal("a set just sent is not counted as held")
			}
			c.since(t, a, b, r, l, sent)
			if err := pusher.catchUp(); err != nil {
				t.Fatal(err)
			}
			if got := held.at(pusher.standing("d1")) != nil; got != c.holds {
				t.Errorf("the replica counts the bundles as held: %t, want %t", got, c.holds)
			}
		})
	}
}

// Verifies: DEV-021.
// A replica that finds the event log trimmed past what it read may have
// missed a refusal: it counts on nothing it sent before.
func TestStandingAfterAGap_DEV_021(t *testing.T) {
	a, b, _ := replicas(t)
	lim := relayLimits{events: 4, bytes: 1 << 20, eventBytes: 1 << 20, commands: 10, lifetime: time.Hour}
	pusher := a.room("s", &lim)
	r := b.room("s", &lim)
	l, err := r.attach("d1")
	if err != nil {
		t.Fatal(err)
	}
	report(t, r, l, 1, &pluxv1.DevEvent{Payload: &pluxv1.DevEvent_Log{Log: &pluxv1.LogEvent{}}})
	if err := pusher.catchUp(); err != nil {
		t.Fatal(err)
	}
	before := pusher.standing("d1")
	for seq := uint64(2); seq < 40; seq++ {
		report(t, r, l, seq, &pluxv1.DevEvent{Payload: &pluxv1.DevEvent_Log{Log: &pluxv1.LogEvent{}}})
	}
	if err := pusher.catchUp(); err != nil {
		t.Fatal(err)
	}
	if after := pusher.standing("d1"); after.doubts == before.doubts {
		t.Error("the replica counts on what it sent before entries it never read")
	}
}

// Verifies: DEV-010.
// A refused frame is sent again once: when it is the device's newest, left
// bundles out, and failed for a reason that can pass.
func TestTakeRetry_DEV_010(t *testing.T) {
	for name, c := range map[string]struct {
		sections []string
		code     plxerr.Code
		newer    bool
		want     bool
	}{
		"bundles left out":        {[]string{"p"}, plxerr.DevBundleSignatureInvalid, false, true},
		"a file that failed":      {[]string{"p"}, plxerr.SyncFailed, false, true},
		"every bundle was there":  {[]string{"app", "p"}, plxerr.DevBundleSignatureInvalid, false, false},
		"a feature is lacking":    {[]string{"p"}, plxerr.UnsupportedRequiredFeature, false, false},
		"a newer frame went out":  {[]string{"p"}, plxerr.SyncFailed, true, false},
		"an app's error, a no-op": {[]string{"p"}, plxerr.ResourceNotFound, false, false},
	} {
		t.Run(name, func(t *testing.T) {
			a, b, _ := replicas(t)
			r, l := socketOn(t, b, "d1", 0)
			sent := bundleOf(t, 1, c.sections...)
			if err := a.Deliver("s", "d1", sent); err != nil {
				t.Fatal(err)
			}
			if c.newer {
				if err := a.Deliver("s", "d1", bundleOf(t, 2, "app", "p")); err != nil {
					t.Fatal(err)
				}
			}
			report(t, r, l, 1, hotApply(sent))
			report(t, r, l, 2, failure(c.code))
			if _, ok := r.takeRetry("d1", 1); ok {
				t.Error("an event that is no refusal was answered")
			}
			manifest, ok := r.takeRetry("d1", 2)
			if ok != c.want || (ok && manifest != digestOf(sent.GetBundle().GetManifest())) {
				t.Errorf("sent again: %t (%q), want %t", ok, manifest, c.want)
			}
			// The device claims the same refusal again.
			report(t, r, l, 3, hotApply(sent))
			report(t, r, l, 4, failure(c.code))
			if _, ok := r.takeRetry("d1", 4); ok {
				t.Error("the frame was sent again twice")
			}
		})
	}
}
