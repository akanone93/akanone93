// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession_test

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/coder/websocket"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// logState reads a session's patch log: its last entry and its bytes.
func (f *pushFixture) logState(t *testing.T, sessionID string) dbgen.DevSessionPatchLogStateRow {
	t.Helper()
	var out dbgen.DevSessionPatchLogStateRow
	err := f.Tx(context.Background(), func(ctx context.Context, tx pgx.Tx) error {
		var err error
		out, err = dbgen.New(tx).DevSessionPatchLogState(ctx, storage.MustUUID(sessionID))
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// revised replaces the first state's default with a revision condition.
func revised(value any, rev int64) devsession.DocumentPatch {
	p := replace("/state/1/default", value)
	p.IfRevision = rev
	return p
}

// Verifies: DEV-021, DEV-010.
// A CLI session's patches live in the database: a patch pushed on replica A
// is in the draft replica B compiles, after B replays the log, and A
// catches up with what B pushed.
func TestPushPatch_LogReplaysOnAnotherReplica_DEV_021_DEV_010(t *testing.T) {
	f := newPushFixture(t, 0)
	b, err := devsession.New(f.opts)
	if err != nil {
		t.Fatal(err)
	}
	s, _ := f.open(t)
	f.pairDevices(t, s, 1)
	ctx := context.Background()
	if _, err := f.push(s, revised(json.Number("24"), 1)); err != nil {
		t.Fatal(err)
	}
	// Revision 2 holds only on a draft that has the first patch.
	res, err := b.PushPatch(ctx, f.Developer, s.ID, []devsession.DocumentPatch{revised(json.Number("36"), 2)})
	if err != nil {
		t.Fatalf("replica B: %v", err)
	}
	if res.BundleSequence != 2 {
		t.Errorf("replica B pushed bundle %d, want 2", res.BundleSequence)
	}
	res, err = f.push(s, revised(json.Number("48"), 3))
	if err != nil {
		t.Fatalf("replica A after B: %v", err)
	}
	if res.BundleSequence != 3 {
		t.Errorf("replica A pushed bundle %d, want 3", res.BundleSequence)
	}
	if st := f.logState(t, s.ID); st.LastSeq != 3 || st.TotalBytes <= 0 {
		t.Errorf("log = %+v, want three entries", st)
	}
	_, err = b.PushPatch(ctx, f.Developer, s.ID, []devsession.DocumentPatch{revised(json.Number("60"), 3)})
	wantCode(t, err, plxerr.DevPatchRejected, "a stale revision on a replica that caught up")
}

// Verifies: DEV-010.
// devSession.patchLogBytes bounds a session's log: a push beyond it is
// refused and leaves the log as it was.
func TestPushPatch_LogBoundRefuses_DEV_010(t *testing.T) {
	f := newPushFixtureWith(t, map[limits.Key]int64{limits.DevSessionPatchLogBytes: 120})
	s, _ := f.open(t)
	if _, err := f.push(s, replace("/state/1/default", json.Number("24"))); err != nil {
		t.Fatal(err)
	}
	before := f.logState(t, s.ID)
	_, err := f.push(s, replace("/state/1/default", json.Number("36")))
	wantCode(t, err, plxerr.LimitExceeded, "a push beyond devSession.patchLogBytes")
	if after := f.logState(t, s.ID); after != before {
		t.Errorf("log = %+v after a refused push, want %+v", after, before)
	}
}

// Verifies: DEV-010.
// The log goes with its session.
func TestEndSession_DropsPatchLog_DEV_010(t *testing.T) {
	f := newPushFixture(t, 0)
	s, _ := f.open(t)
	if _, err := f.push(s, replace("/state/1/default", json.Number("24"))); err != nil {
		t.Fatal(err)
	}
	if _, err := f.svc.EndSession(context.Background(), f.Developer, s.ID); err != nil {
		t.Fatal(err)
	}
	if st := f.logState(t, s.ID); st.LastSeq != 0 {
		t.Errorf("log = %+v after the session ended", st)
	}
}

// Verifies: STU-130, DEV-010.
// A Studio session takes no patches: Studio never sends an edit twice.
func TestPushPatch_StudioSessionRefused_STU_130(t *testing.T) {
	f := newPushFixture(t, 0)
	s, _, err := f.svc.CreateSessionOfKind(context.Background(), f.Developer, f.App, f.Envs["development"], devsession.KindStudio)
	if err != nil {
		t.Fatal(err)
	}
	if s.Kind != devsession.KindStudio {
		t.Errorf("kind = %q", s.Kind)
	}
	_, err = f.push(s, replace("/state/1/default", json.Number("24")))
	wantCode(t, err, plxerr.DevPatchRejected, "a patch to a Studio session")
}

// lateSigner is fileSigner for a fixture made after the options.
type lateSigner struct{ f *fixture }

func (g *lateSigner) SignDocument(ctx context.Context, q *dbgen.Queries, env dbgen.Environment, canonical []byte) ([]release.ManifestSignature, error) {
	return fileSigner{g.f}.SignDocument(ctx, q, env, canonical)
}

// Verifies: STU-130, DEV-010, DEV-021.
// A Studio session follows the stored draft: an accepted write on replica A
// is compiled and pushed through the session's frame stream to the device
// whose socket is on replica B. A CLI session of the same app is not
// pushed to.
func TestDraftWritten_PushesToStudioSessions_STU_130_DEV_021(t *testing.T) {
	shared := sharedLayer(t)
	signer := &lateSigner{}
	var opts devsession.Options
	a := newRelayWith(t, nil, func(o *devsession.Options) {
		o.Shared, o.Drafts, o.Signer = shared, drafts{t}, signer
		o.CompileOptions = func(context.Context, pgx.Tx, string, string, string) (compiler.Options, error) {
			co := compiler.DefaultOptions()
			co.IconFont = func(set icons.Set, names []string) ([]byte, error) { return []byte(string(set)), nil }
			return co, nil
		}
		opts = *o
	})
	signer.f = a.fixture
	t.Cleanup(a.svc.Close)
	opts.Deliverer = nil
	svcB, err := devsession.New(opts)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(svcB.Close)
	fb := *a.fixture
	fb.svc = svcB
	b := &relay{fixture: &fb, used: map[string]bool{}}
	b.srv = newSocketServer(t, svcB, b.proof)

	ctx := context.Background()
	s, _, err := a.svc.CreateSessionOfKind(ctx, a.Developer, a.App, a.Envs["development"], devsession.KindStudio)
	if err != nil {
		t.Fatal(err)
	}
	cli, _ := a.open(t)
	d := a.pairDevice(t, s.ID, "device-1")
	k := b.connect(t, d.Ticket, d.key, &pluxv1.DevDeviceHello{})
	k.c.SetReadLimit(1 << 24) // a first bundle carries every section
	nextBundle := func() *pluxv1.DevBundleFrame {
		for range 4 {
			if b := k.next(t).GetBundle(); b != nil {
				return b
			}
		}
		return nil
	}
	// The device connected fresh, so it is welcomed with the whole draft
	// first (TestWelcome_FreshDeviceReceivesTheDraft); the write is pushed
	// after it. Writing before the welcome is out would let the two coalesce
	// into one push that names no document.
	if bundle := nextBundle(); bundle == nil || bundle.GetBundleSequence() != 1 || len(bundle.GetSections()) == 0 {
		t.Fatalf("the device received %v, want the first bundle", bundle)
	}
	a.svc.DraftWritten(ctx, a.Developer, a.App, "", []string{calculator})
	if bundle := nextBundle(); bundle == nil || bundle.GetBundleSequence() != 2 {
		t.Fatalf("the device received %v, want the bundle of the write", bundle)
	}
	// Every push went to the Studio session, the written document's among
	// them, and none to the CLI session.
	wrote := false
	for _, e := range a.Audit(t, "devsession.patched") {
		if e.TargetID != s.ID {
			t.Errorf("a push went to %s, want only the Studio session %s (not %s)", e.TargetID, s.ID, cli.ID)
		}
		wrote = wrote || strings.Contains(e.Detail, calculator)
	}
	if !wrote {
		t.Errorf("no push named the written document %s", calculator)
	}
}

// newSocketServer serves a replica's device sockets.
func newSocketServer(t *testing.T, svc *devsession.Service, proof devsession.ProofFunc) *httptest.Server {
	t.Helper()
	mux := http.NewServeMux()
	mux.Handle("GET "+devsession.SocketPath, svc.SocketHandler(proof))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	return srv
}

// newStudioRelay is a relay whose sessions can follow the stored draft.
func newStudioRelay(t *testing.T) *relay {
	t.Helper()
	return newStudioRelayWith(t, nil)
}

// newStudioRelayWith is newStudioRelay with the options changed by tune.
func newStudioRelayWith(t *testing.T, tune func(*devsession.Options)) *relay {
	t.Helper()
	signer := &lateSigner{}
	r := newRelayWith(t, nil, func(o *devsession.Options) {
		o.Shared, o.Drafts, o.Signer = sharedLayer(t), drafts{t}, signer
		o.CompileOptions = func(context.Context, pgx.Tx, string, string, string) (compiler.Options, error) {
			co := compiler.DefaultOptions()
			co.IconFont = func(set icons.Set, names []string) ([]byte, error) { return []byte(string(set)), nil }
			return co, nil
		}
		if tune != nil {
			tune(o)
		}
	})
	signer.f = r.fixture
	t.Cleanup(r.svc.Close)
	return r
}

// firstBundle reads a device's first four frames until a bundle; nil when
// none of them is one.
func firstBundle(t *testing.T, k *client) *pluxv1.DevBundleFrame {
	t.Helper()
	for range 4 {
		if b := k.next(t).GetBundle(); b != nil {
			return b
		}
	}
	return nil
}

// Verifies: DEV-010, DEV-021, STU-130.
// A device that connects to a Studio session without having carried out
// any frame (a fresh pairing, a restarted app) is sent the stored draft,
// whole, at once: it shows the draft rather than the release it held. The
// push is the server's own, audited as such. A reconnecting device that
// carried out frames is not sent it again.
func TestWelcome_FreshDeviceReceivesTheDraft_DEV_010_DEV_021(t *testing.T) {
	r := newStudioRelay(t)
	ctx := context.Background()
	s, _, err := r.svc.CreateSessionOfKind(ctx, r.Developer, r.App, r.Envs["development"], devsession.KindStudio)
	if err != nil {
		t.Fatal(err)
	}
	d := r.pairDevice(t, s.ID, "device-1")
	k := r.connect(t, d.Ticket, d.key, &pluxv1.DevDeviceHello{})
	k.c.SetReadLimit(1 << 24) // a first bundle carries every section
	b := firstBundle(t, k)
	if b == nil || b.GetBundleSequence() != 1 || len(b.GetSections()) < 2 {
		t.Fatalf("the fresh device received %v, want the whole draft", b)
	}
	got := r.Audit(t, "devsession.patched")
	if len(got) != 1 || got[0].TargetID != s.ID {
		t.Errorf("audit = %+v, want one push", got)
	}
	var kind string
	err = r.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT actor_kind FROM audit_log WHERE action = 'devsession.patched'`).Scan(&kind) //nolint:wrapcheck // a test
	})
	if err != nil || kind != "system" {
		t.Errorf("the push was audited as %q (%v), want the server's own", kind, err)
	}
	_ = k.c.Close(websocket.StatusNormalClosure, "")

	renewed, err := r.svc.RenewSocketTicket(ctx, d.caller, s.ID, d.DeviceID)
	if err != nil {
		t.Fatal(err)
	}
	r.connect(t, renewed.Ticket, d.key, &pluxv1.DevDeviceHello{LastServerSequence: 1})
	time.Sleep(500 * time.Millisecond)
	if n := len(r.Audit(t, "devsession.patched")); n != 1 {
		t.Errorf("a reconnecting device that carried out the bundle was pushed again: %d pushes", n)
	}
}

// Verifies: DEV-010.
// A CLI session pushes its own files: a device connecting to one is not
// sent the stored draft.
func TestWelcome_CLISessionIsLeftAlone_DEV_010(t *testing.T) {
	r := newStudioRelay(t)
	s, _ := r.open(t)
	d := r.pairDevice(t, s.ID, "device-1")
	r.connect(t, d.Ticket, d.key, &pluxv1.DevDeviceHello{})
	time.Sleep(500 * time.Millisecond)
	if n := len(r.Audit(t, "devsession.patched")); n != 0 {
		t.Errorf("a CLI session's device was pushed the stored draft: %d pushes", n)
	}
}

// Verifies: DEV-010, DEV-021.
// A device that connects afresh while the draft is unchanged is sent the
// bundle already signed, whole, and nothing else happens: no new signature,
// no audit entry, no push to the session's other devices (#275). Before, a
// phone that reconnected in a loop cost a compile, a signature and a push to
// every device each time.
func TestWelcome_UnchangedDraftReusesItsSignedBundle_DEV_010(t *testing.T) {
	r := newStudioRelay(t)
	ctx := context.Background()
	s, _, err := r.svc.CreateSessionOfKind(ctx, r.Developer, r.App, r.Envs["development"], devsession.KindStudio)
	if err != nil {
		t.Fatal(err)
	}
	d := r.pairDevice(t, s.ID, "device-1")
	k := r.connect(t, d.Ticket, d.key, &pluxv1.DevDeviceHello{})
	k.c.SetReadLimit(1 << 24)
	first := firstBundle(t, k)
	if first == nil || first.GetBundleSequence() != 1 {
		t.Fatalf("the fresh device received %v, want the first bundle", first)
	}
	_ = k.c.Close(websocket.StatusNormalClosure, "")

	// The same phone comes back as if restarted, twice, and a second one joins.
	for range 2 {
		renewed, err := r.svc.RenewSocketTicket(ctx, d.caller, s.ID, d.DeviceID)
		if err != nil {
			t.Fatal(err)
		}
		again := r.connect(t, renewed.Ticket, d.key, &pluxv1.DevDeviceHello{})
		again.c.SetReadLimit(1 << 24)
		b := firstBundle(t, again)
		if b == nil || b.GetBundleSequence() != 1 || len(b.GetSections()) != len(first.GetSections()) ||
			string(b.GetManifest()) != string(first.GetManifest()) {
			t.Fatalf("the restarted device received %v, want the signed bundle 1, whole", b)
		}
		_ = again.c.Close(websocket.StatusNormalClosure, "")
	}
	d2 := r.pairDevice(t, s.ID, "device-2")
	k2 := r.connect(t, d2.Ticket, d2.key, &pluxv1.DevDeviceHello{})
	k2.c.SetReadLimit(1 << 24)
	if b := firstBundle(t, k2); b == nil || b.GetBundleSequence() != 1 || len(b.GetSections()) != len(first.GetSections()) {
		t.Fatalf("the second device received %v, want the signed bundle 1, whole", b)
	}
	if n := len(r.Audit(t, "devsession.patched")); n != 1 {
		t.Errorf("%d pushes were signed and audited, want the first one only", n)
	}
}
