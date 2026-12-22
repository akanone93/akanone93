// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession_test

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"testing"
	"time"

	"github.com/coder/websocket"

	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// fakeRuntime is a device that answers its bundle frames as the Flutter runtime
// does: a hotApply event for each, and right after it an error event when it
// refused the set, or when it applied it and reset state (PLX-9231).
type fakeRuntime struct {
	*client
	// seq is the device's own event sequence, frame the number of the last
	// frame it received.
	seq   uint64
	frame uint64
}

// bundle reads frames until a bundle frame.
func (d *fakeRuntime) bundle(t *testing.T) *pluxv1.DevBundleFrame {
	t.Helper()
	for {
		f := d.next(t)
		if n := f.GetSequence(); n != 0 {
			d.frame = n
		}
		if b := f.GetBundle(); b != nil {
			return b
		}
	}
}

// answer sends the runtime's answer to a frame and waits until the server
// has taken it. A code other than zero is sent as the error event.
func (d *fakeRuntime) answer(t *testing.T, b *pluxv1.DevBundleFrame, pages, scopes []string, code plxerr.Code) {
	t.Helper()
	sum := sha256.Sum256(b.GetManifest())
	d.seq++
	d.event(t, d.seq, &pluxv1.DevEvent{Payload: &pluxv1.DevEvent_HotApply{HotApply: &pluxv1.HotApplyEvent{
		BundleSha256: hex.EncodeToString(sum[:]), PagesApplied: pages, ScopesReset: scopes, ApplyMicros: 1000,
	}}})
	if code != 0 {
		d.seq++
		d.event(t, d.seq, errorEvent(code))
	}
	for _, f := range d.ackedUpTo(t, d.seq) {
		if f.GetBundle() != nil {
			t.Fatalf("the device was sent bundle %d before its answer was acknowledged", f.GetBundle().GetBundleSequence())
		}
	}
}

func (d *fakeRuntime) applied(t *testing.T, b *pluxv1.DevBundleFrame) {
	t.Helper()
	d.answer(t, b, []string{"page"}, nil, 0)
}

func (d *fakeRuntime) refuse(t *testing.T, b *pluxv1.DevBundleFrame, code plxerr.Code) {
	t.Helper()
	d.answer(t, b, nil, nil, code)
}

func errorEvent(code plxerr.Code) *pluxv1.DevEvent {
	return &pluxv1.DevEvent{Payload: &pluxv1.DevEvent_Error{Error: &pluxv1.ErrorEvent{Error: &pluxv1.DevError{Code: code.String()}}}}
}

// attachRuntime connects a paired device to a replica.
func attachRuntime(t *testing.T, r *relay, d paired, hello *pluxv1.DevDeviceHello) *fakeRuntime {
	t.Helper()
	k := r.connect(t, d.Ticket, d.key, hello)
	k.c.SetReadLimit(1 << 24) // a first bundle carries every section
	return &fakeRuntime{client: k}
}

// push replaces the default of the calculator's amount in a CLI session.
func (r *relay) push(t *testing.T, s devsession.Session, amount string) {
	t.Helper()
	_, err := r.svc.PushPatch(context.Background(), r.Developer, s.ID, []devsession.DocumentPatch{replace("/state/1/default", json.Number(amount))})
	if err != nil {
		t.Fatal(err)
	}
}

// wantBundle checks a frame's number and how many bundles it carries.
func wantBundle(t *testing.T, what string, b *pluxv1.DevBundleFrame, seq uint64, sections int) {
	t.Helper()
	if b.GetBundleSequence() != seq || len(b.GetSections()) != sections {
		t.Fatalf("%s: bundle %d with %d sections, want bundle %d with %d", what, b.GetBundleSequence(), len(b.GetSections()), seq, sections)
	}
}

// settle is how long a frame that must not come is waited for.
const settle = 300 * time.Millisecond

// Verifies: DEV-010, DEV-021.
// A device that refused a frame holds none of the bundles the frame named.
// The frame is sent again, whole and once, when it had left bundles out and
// another try can help; and the next edit carries every bundle. A set the
// device then applies is left out of the edits after it again.
func TestRefusedFrame_TheNextCarriesEveryBundle_DEV_010(t *testing.T) {
	r := newStudioRelay(t)
	s, _ := r.open(t)
	d := attachRuntime(t, r, r.pairDevice(t, s.ID, "device-1"), &pluxv1.DevDeviceHello{})
	r.push(t, s, "24")
	first := d.bundle(t)
	all := len(first.GetSections())
	if all < 2 {
		t.Fatalf("the first push carries %d bundles, want the app's and the plugin's", all)
	}
	d.applied(t, first)

	r.push(t, s, "36")
	second := d.bundle(t)
	wantBundle(t, "the edit after an applied set", second, 2, 1)
	d.refuse(t, second, plxerr.SyncFailed)
	again := d.bundle(t)
	wantBundle(t, "the refused frame again", again, 2, all)
	if string(again.GetManifest()) != string(second.GetManifest()) {
		t.Error("the refused bundle was signed anew, want the one that was signed")
	}
	d.refuse(t, again, plxerr.SyncFailed)
	time.Sleep(settle)

	r.push(t, s, "48")
	third := d.bundle(t) // bundle 2 a third time would come before it
	wantBundle(t, "the edit after a refused set", third, 3, all)
	d.applied(t, third)
	r.push(t, s, "60")
	wantBundle(t, "the edit after the set was applied", d.bundle(t), 4, 1)
}

// Verifies: DEV-010.
// A refusal that every try meets (a feature the runtime lacks) is not
// answered with the frame again; the next edit carries every bundle.
func TestRefusedFrame_PermanentIsNotSentAgain_DEV_010(t *testing.T) {
	r := newStudioRelay(t)
	s, _ := r.open(t)
	d := attachRuntime(t, r, r.pairDevice(t, s.ID, "device-1"), &pluxv1.DevDeviceHello{})
	r.push(t, s, "24")
	first := d.bundle(t)
	all := len(first.GetSections())
	d.applied(t, first)
	r.push(t, s, "36")
	d.refuse(t, d.bundle(t), plxerr.UnsupportedRequiredFeature)
	time.Sleep(settle)
	r.push(t, s, "48")
	wantBundle(t, "the edit after a refused set", d.bundle(t), 3, all)
}

// Verifies: DEV-010.
// An error that is no refusal changes nothing: state reset by an applied set
// (PLX-9231), and an error the app raises on the new pages.
func TestAppliedFrame_ErrorsAreNoRefusal_DEV_010(t *testing.T) {
	r := newStudioRelay(t)
	s, _ := r.open(t)
	d := attachRuntime(t, r, r.pairDevice(t, s.ID, "device-1"), &pluxv1.DevDeviceHello{})
	r.push(t, s, "24")
	d.answer(t, d.bundle(t), nil, []string{"page/state"}, plxerr.HotApplyRefused)
	r.push(t, s, "36")
	b := d.bundle(t)
	wantBundle(t, "the edit after a set that reset state", b, 2, 1)
	d.answer(t, b, []string{"page"}, nil, plxerr.SyncFailed)
	time.Sleep(settle)
	r.push(t, s, "48")
	wantBundle(t, "the edit after a set whose page failed", d.bundle(t), 3, 1)
}

// Verifies: DEV-010, DEV-021.
// A device that lost the network while it applied a frame reconnects with
// the frame carried out and reports the refusal then: the frame is sent
// again as if it had stayed.
func TestRefusedFrame_ReportedAfterAReconnect_DEV_021(t *testing.T) {
	r := newStudioRelay(t)
	s, _ := r.open(t)
	p := r.pairDevice(t, s.ID, "device-1")
	d := attachRuntime(t, r, p, &pluxv1.DevDeviceHello{})
	r.push(t, s, "24")
	first := d.bundle(t)
	d.applied(t, first)
	r.push(t, s, "36")
	second := d.bundle(t)
	_ = d.c.Close(websocket.StatusNormalClosure, "")

	renewed, err := r.svc.RenewSocketTicket(context.Background(), p.caller, s.ID, p.DeviceID)
	if err != nil {
		t.Fatal(err)
	}
	p.Ticket = renewed.Ticket
	back := attachRuntime(t, r, p, &pluxv1.DevDeviceHello{LastServerSequence: d.frame, LastAcknowledgedEvent: d.seq})
	back.seq = d.seq
	back.refuse(t, second, plxerr.SyncFailed)
	wantBundle(t, "the refused frame after the reconnect", back.bundle(t), 2, len(first.GetSections()))
}

// Verifies: DEV-010, DEV-021.
// The device's socket is on replica B and the pushes come from replica A: A
// reads the refusal from the session's log and sends every bundle. What B
// pushed in between took the place of A's set too, so A does not count on
// the bundles it sent before it.
func TestRefusedFrame_AnotherReplicaPushes_DEV_021(t *testing.T) {
	a, b := twoReplicas(t)
	s, _ := a.open(t)
	d := attachRuntime(t, b, a.pairDevice(t, s.ID, "device-1"), &pluxv1.DevDeviceHello{})
	a.push(t, s, "24")
	first := d.bundle(t)
	all := len(first.GetSections())
	d.applied(t, first)
	a.push(t, s, "36")
	second := d.bundle(t)
	wantBundle(t, "the edit after an applied set", second, 2, 1)
	d.refuse(t, second, plxerr.DevBundleSignatureInvalid)
	time.Sleep(settle)
	a.push(t, s, "48")
	third := d.bundle(t)
	wantBundle(t, "the edit after a set refused on replica B", third, 3, all)
	d.applied(t, third)

	b.push(t, s, "60")
	fourth := d.bundle(t)
	wantBundle(t, "replica B's first push", fourth, 4, all)
	d.applied(t, fourth)
	a.push(t, s, "48")
	wantBundle(t, "replica A undoing replica B's edit", d.bundle(t), 5, all)
}

// Verifies: DEV-010, DEV-021, STU-130.
// A Studio session's frame, pushed by replica A and refused on replica B,
// which never had its bundles: B compiles the stored draft and sends it
// whole, under a number of its own, so the device does not take it for an
// old one.
func TestRefusedFrame_StudioDraftFromAnotherReplica_DEV_021(t *testing.T) {
	a, b := twoReplicas(t)
	ctx := context.Background()
	s, _, err := a.svc.CreateSessionOfKind(ctx, a.Developer, a.App, a.Envs["development"], devsession.KindStudio)
	if err != nil {
		t.Fatal(err)
	}
	d := attachRuntime(t, b, a.pairDevice(t, s.ID, "device-1"), &pluxv1.DevDeviceHello{})
	welcome := d.bundle(t)
	all := len(welcome.GetSections())
	d.applied(t, welcome)
	write := func() { a.svc.DraftWritten(ctx, a.Developer, a.App, "", []string{calculator}) }
	write()
	second := d.bundle(t)
	wantBundle(t, "replica A's first push", second, 2, all)
	d.applied(t, second)
	write()
	third := d.bundle(t)
	wantBundle(t, "replica A's second push of the same draft", third, 3, 0)
	d.refuse(t, third, plxerr.DevBundleSignatureInvalid)
	wantBundle(t, "the draft again from replica B", d.bundle(t), 4, all)
}

// twoReplicas is newStudioRelay as two api replicas on one database and one
// shared layer.
func twoReplicas(t *testing.T) (a, b *relay) {
	t.Helper()
	shared := sharedLayer(t)
	var opts devsession.Options
	a = newStudioRelayWith(t, func(o *devsession.Options) { o.Shared = shared; opts = *o })
	opts.Deliverer = nil
	svc, err := devsession.New(opts)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(svc.Close)
	fb := *a.fixture
	fb.svc = svc
	b = &relay{fixture: &fb, used: map[string]bool{}}
	b.srv = newSocketServer(t, svc, b.proof)
	return a, b
}
