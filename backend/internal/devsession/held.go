// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession

import (
	"encoding/json"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
)

// What a device holds (DEV-010, DEV-021). A push leaves out the bundles the
// device has from the push before, but only the device knows which those are:
// it may have refused the set, started afresh, or been sent another one by
// another replica. All of it passes through the session's logs, which a
// replica reads before it pushes, so each replica's relay notes it there. In
// doubt a device holds nothing: its next frame then carries every bundle,
// which costs bandwidth, where a bundle left out that the device lacks costs
// the frame and every one after it.

// heldBundles are the bundles this replica last sent a device, with what the
// session's logs said of the device then.
type heldBundles struct {
	refs map[string]bool
	// manifest is the hash of the frame's manifest, doubts the device's
	// standing when it was sent.
	manifest string
	doubts   uint64
}

// at returns the bundles the device still holds for certain: those of the
// last set it was sent, unless something since puts that in doubt or the
// last set is another replica's.
func (h heldBundles) at(now standing) map[string]bool {
	if h.doubts != now.doubts || (now.manifest != "" && now.manifest != h.manifest) {
		return nil
	}
	return h.refs
}

// standing is what the session's logs say of the bundles a device holds.
type standing struct {
	// manifest is the hash of the manifest of the newest bundle frame for
	// the device, whichever replica pushed it.
	manifest string
	// doubts counts what puts in doubt that the device holds the set it was
	// sent: a refusal, a fresh start, events that were lost.
	doubts uint64
}

// standing returns what the logs, as far as this replica read them, say of a
// device.
func (r *room) standing(deviceID string) standing {
	r.mu.Lock()
	defer r.mu.Unlock()
	d := r.device(deviceID)
	return standing{manifest: d.bundle.manifest, doubts: r.gaps + d.doubts}
}

// lastBundle is the newest bundle frame for a device.
type lastBundle struct {
	number   uint64
	manifest string
	// partial says that the frame left out bundles its manifest names, and
	// again that the device was sent it once more.
	partial, again bool
}

// lastBundleOf describes a bundle frame. A manifest it cannot read, which
// this server never sends, counts as complete.
func lastBundleOf(number uint64, f *pluxv1.DevBundleFrame) lastBundle {
	out := lastBundle{number: number, manifest: digestOf(f.GetManifest())}
	var envelope struct {
		Signed []byte `json:"signed"`
	}
	var doc release.SignedManifest
	if json.Unmarshal(f.GetManifest(), &envelope) != nil || json.Unmarshal(envelope.Signed, &doc) != nil {
		return out
	}
	carries := func(ref string) bool { _, ok := f.GetSections()[ref]; return ok }
	out.partial = !carries(doc.AppBundle.Hash) ||
		slices.ContainsFunc(doc.Plugins, func(p release.SignedPlugin) bool { return !carries(p.Hash) })
	return out
}

// refusal is a device's answer that it did not take a frame.
type refusal struct {
	// seq is the device's own number of the error event.
	seq            uint64
	manifest, code string
}

// heard notes what an event of the device says of the bundles it holds; the
// caller holds the room's lock. The device answers every bundle frame with a
// hotApply event. One that names no page and no scope changed nothing the
// device shows, and when the event right after it is an error, the device
// refused the set.
func (d *relayDevice) heard(deviceSeq uint64, ev *pluxv1.DevEvent) {
	if deviceSeq == 0 {
		return // the server's own event about the device
	}
	unchanged := d.unchanged
	d.unchanged = ""
	switch {
	case ev.GetHotApply() != nil:
		if h := ev.GetHotApply(); len(h.GetPagesApplied()) == 0 && len(h.GetScopesReset()) == 0 {
			d.unchanged = h.GetBundleSha256()
		}
	case ev.GetError() != nil && unchanged != "":
		d.doubts++
		d.refused = refusal{seq: deviceSeq, manifest: unchanged, code: ev.GetError().GetError().GetCode()}
	case ev.GetDrop() != nil:
		d.doubts++ // the answer to a frame may be among what was dropped
	}
}

// curable are the refusals another try can cure: a set the device could not
// complete or verify, and a file that did not arrive or arrived damaged. A
// device that lacks a feature or the room for the set refuses it every time.
var curable = []string{
	plxerr.DevBundleSignatureInvalid.String(), plxerr.AssetHashMismatch.String(), plxerr.SyncFailed.String(),
}

// takeRetry reports, with the hash of its manifest, that the device refused
// with the event it numbered deviceSeq a frame to send it again: its newest,
// which left bundles out, for a reason that can pass. It does so once for a
// frame, and what is sent again is complete, so a device that goes on
// refusing is not sent it for ever.
func (r *room) takeRetry(deviceID string, deviceSeq uint64) (string, bool) {
	r.mu.Lock()
	defer r.mu.Unlock()
	d := r.device(deviceID)
	if d.refused.seq != deviceSeq || d.refused.manifest != d.bundle.manifest ||
		!d.bundle.partial || d.bundle.again || !slices.Contains(curable, d.refused.code) {
		return "", false
	}
	d.bundle.again = true
	return d.bundle.manifest, true
}
