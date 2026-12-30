// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"go/parser"
	"go/token"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/prometheus/client_golang/prometheus"
	"github.com/prometheus/client_golang/prometheus/testutil"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

// Verifies: USSD-034.
// A caller gets the published release with its settings and control document.
// The answer serves everyone for a while, and a manifest the runtime holds is
// not sent or verified again.
func TestReleaseIsSyncedAndReused_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	s := g.want(Caller{UserHash: UserHash("a"), Locale: "am-ET", Region: "ET"}, 1)
	if got := s.Release.Environment(); got != testKey {
		t.Errorf("environment %q", got)
	}
	if s.Control.Version() != 1 || s.Control.Expired() || s.Control.Killed("notes", "p", "g") || s.Settings.Profile() != settings.Standard {
		t.Errorf("control %d, settings %+v", s.Control.Version(), s.Settings)
	}
	if c := g.api.callers[0]; c.GetUserHash() != UserHash("a") || c.GetLocale() != "am-ET" || c.GetRegion() != "ET" {
		t.Errorf("the api role was told %v", c)
	}
	first := s.Release
	if g.want(Caller{UserHash: UserHash("b")}, 1); g.api.count("GetManifest") != 1 {
		t.Errorf("%d manifests asked for within the time an answer holds", g.api.count("GetManifest"))
	}
	bundles, snapshots := g.api.count("GetBundle"), g.api.count("GetMetadata")
	g.clock.pass(answerTTL)
	if s = g.want(Caller{}, 1); s.Release != first || g.api.count("GetManifest") != 2 || g.api.count("GetBundle") != bundles {
		t.Error("an unchanged release was fetched again")
	}
	if n := g.api.count("GetMetadata") - snapshots; n != 1 {
		t.Errorf("%d metadata files read for an unchanged manifest, want the timestamp", n)
	}
	g.api.publish(published{sequence: 2, build: build(t, "two")}, nil)
	g.clock.pass(answerTTL)
	if s = g.want(Caller{}, 2); s.Release == first || first.Sequence() != 1 {
		t.Error("the new release replaced the one a session holds")
	}
	// The same release under a manifest that was only signed again.
	bundles = g.api.count("GetBundle")
	g.api.publish(published{sequence: 2, build: build(t, "two")}, nil)
	g.clock.pass(answerTTL)
	if again := g.want(Caller{}, 2); again.Release != s.Release || g.api.count("GetBundle") != bundles {
		t.Error("a manifest that was signed again made the bundles be fetched again")
	}
}

// Verifies: USSD-034, SEC-052.
// The security configuration is the one whose hash the manifest pins.
func TestSettingsOfTheEnvironment_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	g.api.set(func() {
		g.api.config = []byte(`{"overrides":{"noSuchSetting":true,"` + string(settings.EncryptLocalStores) + `":7,"` + string(settings.InactivityLock) + `":null,"` +
			string(settings.InactivityLockTimeout) + `":60,"` + string(settings.PinnedMediaOnly) + `":true,"` + string(settings.RaspRootHookingResponse) + `":"block"},"profile":"strict"}`)
	})
	g.api.publish(published{sequence: 1, build: build(t, "one")}, nil)
	s := g.want(Caller{}, 1)
	if s.Settings.Profile() != settings.Strict || s.Settings.Version() != 4 {
		t.Errorf("settings %+v", s.Settings)
	}
	overrides := map[settings.Key]settings.Value{
		settings.InactivityLockTimeout: settings.IntValue(60), settings.PinnedMediaOnly: settings.BoolValue(true), settings.RaspRootHookingResponse: settings.TextValue("block"),
	}
	for _, def := range settings.All() {
		want, ok := overrides[def.Key]
		if !ok {
			want, _ = def.Defaults.For(settings.Strict)
		}
		if got, ok := s.Settings.Get(def.Key); !ok || got != want {
			t.Errorf("%s = %+v, want %+v", def.Key, got, want)
		}
	}
	if _, ok := s.Settings.Get("noSuchSetting"); ok {
		t.Error("an unknown setting has a value")
	}
	// What the api role writes is what is read here.
	raw, sum, err := seccfg.Config{Version: 1}.DeviceDocument()
	if err != nil {
		t.Fatal(err)
	}
	ref := &configRef{Version: 1, SHA256: "sha256:" + hex.EncodeToString(sum[:])}
	if got, err := readSettings(ref, raw); err != nil || got.Profile() != settings.Standard || got.Version() != 1 {
		t.Errorf("settings %+v: %v", got, err)
	}
	for name, doc := range map[string]string{"not JSON": `{`, "another form": `{"overrides":[],"profile":"strict"}`, "a hash of another kind": ""} {
		sum := sha256.Sum256([]byte(doc))
		ref := &configRef{Version: 1, SHA256: "sha256:" + hex.EncodeToString(sum[:])}
		if doc == "" {
			ref.SHA256 = "sha512:00"
		}
		if _, err := readSettings(ref, []byte(doc)); !isUnverified(err) {
			t.Errorf("%s: %v", name, err)
		}
	}
}

// Verifies: USSD-033.
// A confidential release opens with the key wrapped for this runtime and no
// other, and nothing of it reaches the log.
func TestConfidentialRelease_USSD_033(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	g.api.publish(published{sequence: 2, build: build(t, "two"), sealed: true}, nil)
	g.want(Caller{}, 2)

	key := g.api.content[0]
	for name, info := range map[string][]byte{
		"a device":            bundle.KeyInfo(testRuntime, testApp, testKey, 2),
		"another runtime":     bundle.RuntimeKeyInfo("other", testApp, testKey, 2),
		"another release":     bundle.RuntimeKeyInfo(testRuntime, testApp, testKey, 1),
		"another environment": bundle.RuntimeKeyInfo(testRuntime, testApp, "staging", 2),
	} {
		g.start()
		g.api.set(func() { g.api.stable.msg.ContentKey = g.api.wrap(key, info) })
		if _, err := g.get(Caller{}); !errors.Is(err, plxerr.Sentinel(plxerr.ConfidentialKeyUnavailable)) {
			t.Errorf("a key wrapped for %s: %v", name, err)
		} else {
			g.wantCode(err, plxerr.TextReleaseUnavailable)
		}
	}
	g.start()
	g.api.set(func() { g.api.stable.msg.ContentKey = nil })
	if _, err := g.get(Caller{}); err == nil {
		t.Error("a sealed release opened without a key")
	}
}

// flip changes one bit in the middle of data.
func flip(data []byte) {
	if len(data) > 0 {
		data[len(data)/2] ^= 1
	}
}

// Verifies: SEC-052.
// Whatever is altered on the way is refused, and with it the release: nothing
// is served in a new process, and one that has a release keeps it.
func TestAlteredAnswersAreRefused_SEC_052(t *testing.T) {
	t.Parallel()
	metadata := func(name string, change func(*runtimepb.GetMetadataResponse)) func(string, any) {
		return func(procedure string, answer any) {
			if m, ok := answer.(*runtimepb.GetMetadataResponse); ok && procedure == "GetMetadata" && strings.Contains(string(m.GetDocument()), name) {
				change(m)
			}
		}
	}
	manifest := func(change func(*runtimepb.GetManifestResponse)) func(string, any) {
		return func(_ string, answer any) {
			if m, ok := answer.(*runtimepb.GetManifestResponse); ok && m.GetManifest() != nil {
				own := &runtimepb.Manifest{Signed: slices.Clone(m.GetManifest().GetSigned()), Signatures: []*runtimepb.Signature{{
					KeyId: m.GetManifest().GetSignatures()[0].GetKeyId(), Alg: "ed25519", Signature: slices.Clone(m.GetManifest().GetSignatures()[0].GetSignature()),
				}}}
				m.Manifest = own
				change(m)
			}
		}
	}
	chunk := func(change func(*runtimepb.GetBundleResponse)) func(string, any) {
		return func(_ string, answer any) {
			if m, ok := answer.(*runtimepb.GetBundleResponse); ok {
				change(m)
			}
		}
	}
	for _, tc := range []struct {
		name   string
		sealed bool
		alter  func(string, any)
	}{
		{"manifest", false, manifest(func(m *runtimepb.GetManifestResponse) {
			m.Manifest.Signed = []byte(strings.Replace(string(m.Manifest.Signed), `"releaseSequence":2`, `"releaseSequence":3`, 1))
		})},
		{"signature of the manifest", false, manifest(func(m *runtimepb.GetManifestResponse) { flip(m.Manifest.Signatures[0].Signature) })},
		{"no signature", false, manifest(func(m *runtimepb.GetManifestResponse) { m.Manifest.Signatures = nil })},
		{"configuration", false, manifest(func(m *runtimepb.GetManifestResponse) { m.Config = []byte(`{"overrides":{},"profile":"standard"}`) })},
		{"no configuration", false, manifest(func(m *runtimepb.GetManifestResponse) { m.Config = nil })},
		{"timestamp", false, metadata(`"timestamp"`, func(m *runtimepb.GetMetadataResponse) { flip(m.Document) })},
		{"no timestamp", false, metadata(`"timestamp"`, func(m *runtimepb.GetMetadataResponse) { m.Document, m.Missing = nil, true })},
		{"snapshot", false, metadata(`"snapshot"`, func(m *runtimepb.GetMetadataResponse) { m.Document = append(m.Document, ' ') })},
		{"root", false, metadata(`"root"`, func(m *runtimepb.GetMetadataResponse) { flip(m.Document) })},
		{"header of a bundle", false, chunk(func(m *runtimepb.GetBundleResponse) { flip(m.Chunk[:40]) })},
		{"content of a bundle", false, chunk(func(m *runtimepb.GetBundleResponse) { m.Chunk[len(m.Chunk)-9] ^= 1 })},
		{"longer bundle", false, chunk(func(m *runtimepb.GetBundleResponse) { m.Chunk = append(m.Chunk, 0) })},
		{"no bundle", false, chunk(func(m *runtimepb.GetBundleResponse) { m.Chunk = nil })},
		{"content of a sealed bundle", true, chunk(func(m *runtimepb.GetBundleResponse) { m.Chunk[len(m.Chunk)-9] ^= 1 })},
		{"content key", true, manifest(func(m *runtimepb.GetManifestResponse) {
			m.ContentKey = &runtimepb.WrappedKey{EphemeralPublicKey: m.ContentKey.EphemeralPublicKey, Wrapped: slices.Clone(m.ContentKey.Wrapped)}
			flip(m.ContentKey.Wrapped)
		})},
		{"public key of the content key", true, manifest(func(m *runtimepb.GetManifestResponse) {
			m.ContentKey = &runtimepb.WrappedKey{EphemeralPublicKey: []byte{4}, Wrapped: m.ContentKey.Wrapped}
		})},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			g := newRig(t)
			before := g.want(Caller{}, 1)
			g.api.set(func() { g.api.config = []byte(`{"overrides":{},"profile":"strict"}`) })
			g.api.publish(published{sequence: 2, build: build(t, "two"), sealed: tc.sealed}, nil)
			g.api.set(func() { g.api.alter = tc.alter })
			g.clock.pass(answerTTL)
			if tc.name != "root" { // A root that is trusted is not asked for again.
				if s := g.want(Caller{}, 1); s.Release != before.Release {
					t.Error("the release that served was replaced")
				}
			}
			g.start()
			_, err := g.get(Caller{})
			g.wantCode(err, plxerr.TextReleaseUnavailable)
			g.api.set(func() { g.api.alter = nil })
			g.clock.pass(retryAfter)
			g.want(Caller{}, 2)
		})
	}
}

// Verifies: SEC-052, USSD-034.
// A genuine manifest is refused when it is not what was asked for.
func TestManifestMustBeForTheChannel_SEC_052(t *testing.T) {
	t.Parallel()
	const good = `{"type":"manifest","specVersion":1,"version":3,"app":"a","environment":"production","channel":"stable","releaseSequence":2}`
	at := place{app: "a", key: "production"}
	if m, err := parseManifest([]byte(good), at, "stable"); err != nil || m.ReleaseSequence != 2 {
		t.Fatalf("the valid manifest: %v", err)
	}
	for name, change := range map[string][2]string{
		"another app":           {`"app":"a"`, `"app":"b"`},
		"another environment":   {`"environment":"production"`, `"environment":"staging"`},
		"another channel":       {`"channel":"stable"`, `"channel":"beta"`},
		"another document":      {`"type":"manifest"`, `"type":"other"`},
		"a later form":          {`"specVersion":1`, `"specVersion":2`},
		"no release":            {`"releaseSequence":2`, `"releaseSequence":0`},
		"a development session": {`"version":3`, `"version":3,"developmentSession":{"sessionId":"s","sequenceSpace":1}`},
		"not JSON":              {`{`, `[`},
	} {
		if _, err := parseManifest([]byte(strings.Replace(good, change[0], change[1], 1)), at, "stable"); !isUnverified(err) {
			t.Errorf("%s: %v", name, err)
		}
	}
}

// Verifies: SEC-052, USSD-034.
// A pinned root is the only first root accepted, and an environment without a
// pin is refused when pins are required. Rotated roots are followed.
func TestRootsArePinnedAndFollowed_SEC_052(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	genuine, other := sha256.Sum256(g.api.roots[0]), sha256.Sum256([]byte("another root"))
	pin := func(sum [sha256.Size]byte, required bool) func(*Options) {
		return func(o *Options) {
			o.Roots, o.RequireRoots = map[string][sha256.Size]byte{testEnv: sum}, required
		}
	}
	g.start(pin(genuine, true))
	g.want(Caller{}, 1)
	if strings.Contains(g.log.String(), "first use") {
		t.Error("a pinned root is reported as trusted on first use")
	}
	g.start(pin(other, false))
	_, err := g.get(Caller{})
	g.wantCode(err, plxerr.TextReleaseUnavailable)
	g.start(func(o *Options) { o.RequireRoots = true })
	calls := g.api.count("GetMetadata")
	_, err = g.get(Caller{})
	g.wantCode(err, plxerr.TextReleaseUnavailable)
	if g.api.count("GetMetadata") != calls {
		t.Error("an environment without the pin it needs was asked about")
	}

	// New keys for every online role, delegated by a second root.
	g.start(pin(genuine, true))
	g.want(Caller{}, 1)
	g.api.targets, g.api.snapshot, g.api.timestamp = newSigner(t), newSigner(t), newSigner(t)
	g.api.publish(published{sequence: 2, build: build(t, "two")}, nil)
	g.clock.pass(answerTTL)
	g.want(Caller{}, 1)
	g.api.set(func() { g.api.roots = append(g.api.roots, g.api.rootFile(2, g.api.root, g.api.root[1:]...)) })
	g.clock.pass(answerTTL)
	g.want(Caller{}, 2)
	if !strings.Contains(g.log.String(), "signature threshold") {
		t.Error("the refusal of the unknown keys is not in the log")
	}
}

// Verifies: SEC-056, USSD-034.
// A production environment is refused when one of its keys is a development
// key, or when nobody says which kind it is, as on a device; another
// environment is not. The release a runtime serves already goes on when such
// a key comes later.
func TestDevelopmentKeysAreRefusedInProduction_SEC_056(t *testing.T) {
	t.Parallel()
	for name, tc := range map[string]struct {
		key         func(*fakeAPI) signer
		mark        string
		development bool
		serves      bool
	}{
		"a manifest key for development":       {key: func(a *fakeAPI) signer { return a.targets }, mark: updatemeta.EnvDevelopment},
		"a root key for development":           {key: func(a *fakeAPI) signer { return a.root[2] }, mark: updatemeta.EnvDevelopment},
		"a manifest key of an unknown kind":    {key: func(a *fakeAPI) signer { return a.targets }},
		"a development key in development":     {key: func(a *fakeAPI) signer { return a.targets }, mark: updatemeta.EnvDevelopment, development: true, serves: true},
		"a key of unknown kind in development": {key: func(a *fakeAPI) signer { return a.targets }, development: true, serves: true},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			g := newRig(t)
			g.api.set(func() {
				g.api.development, g.api.marked = tc.development, map[string]string{updatemeta.KeyID(tc.key(g.api).public): tc.mark}
			})
			if tc.serves {
				g.want(Caller{}, 1)
				return
			}
			_, err := g.get(Caller{})
			g.wantCode(err, plxerr.TextReleaseUnavailable)
			if !errors.Is(err, updatemeta.ErrDevelopmentKey) {
				t.Errorf("error %v, want a refused key", err)
			}
		})
	}

	g := newRig(t)
	g.want(Caller{}, 1)
	g.api.set(func() {
		g.api.targets = newSigner(t)
		g.api.marked = map[string]string{updatemeta.KeyID(g.api.targets.public): updatemeta.EnvDevelopment}
		g.api.roots = append(g.api.roots, g.api.rootFile(2, g.api.root, g.api.root[1:]...))
	})
	g.api.publish(published{sequence: 2, build: build(t, "two")}, nil)
	g.clock.pass(answerTTL)
	g.want(Caller{}, 1)
	if !strings.Contains(g.log.String(), updatemeta.ErrDevelopmentKey.Error()) {
		t.Error("the refusal of the development key is not in the log")
	}
}

// Verifies: USSD-034, SEC-052.
// No version goes back while the process runs, not even after a refusal of
// the runtime made it forget its releases.
func TestVersionsNeverGoBack_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	old := struct {
		stable                      served
		timestamp, snapshot, direct []byte
	}{g.api.stable, g.api.files["timestamp.json"], g.api.files["1.snapshot.json"], g.api.document}
	g.want(Caller{}, 1)
	g.api.publish(published{sequence: 2, build: build(t, "two")}, nil)
	g.api.direct(2, nil)
	g.clock.pass(staleAfter * defaultPoll)
	if s := g.want(Caller{}, 2); s.Control.Version() != 2 {
		t.Fatalf("control document %d", s.Control.Version())
	}
	rewind := func() {
		g.api.stable, g.api.files["timestamp.json"], g.api.files["1.snapshot.json"], g.api.document = old.stable, old.timestamp, old.snapshot, old.direct
	}
	g.api.set(rewind)
	g.clock.pass(staleAfter * defaultPoll)
	// The runtime still holds the old manifest, so only its version tells.
	if s := g.want(Caller{}, 2); s.Control.Version() != 2 {
		t.Errorf("the control document went back to %d", s.Control.Version())
	}
	g.api.set(func() { g.api.refuse = true })
	g.clock.pass(staleAfter * defaultPoll)
	_, _ = g.get(Caller{})
	g.api.set(func() { g.api.refuse = false })
	g.clock.pass(retryAfter)
	_, err := g.get(Caller{})
	g.wantCode(err, plxerr.TextReleaseUnavailable)
	if !errors.Is(err, updatemeta.ErrRollback) {
		t.Errorf("error %v, want a refused version", err)
	}
}

// Verifies: CHN-010.
// A release that needs what this runtime lacks is refused without fetching
// it, once, and the last compatible one goes on serving.
func TestIncompatibleReleaseKeepsTheLast_CHN_010(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	g.want(Caller{}, 1)
	g.api.publish(published{sequence: 2, build: build(t, "two"), features: []string{"text.future.v9"}}, nil)
	for range 3 {
		g.clock.pass(answerTTL)
		g.want(Caller{}, 1)
	}
	if n := strings.Count(g.log.String(), "cannot run on this server runtime"); n != 1 {
		t.Errorf("the refusal is in the log %d times", n)
	}
	g.start()
	bundles := g.api.count("GetBundle")
	_, err := g.get(Caller{})
	g.wantCode(err, plxerr.TextReleaseUnavailable)
	if g.api.count("GetBundle") != bundles {
		t.Error("the bundles of a release that cannot run were fetched")
	}
	// A bundle that is not enabled on the channel is only known once opened.
	phone := build(t, "one")
	phone.plugins = nil
	g.start()
	g.api.publish(published{sequence: 3, build: phone}, nil)
	_, err = g.get(Caller{})
	g.wantCode(err, plxerr.TextReleaseUnavailable)
	g.api.publish(published{sequence: 4, build: build(t, "two")}, nil)
	g.clock.pass(answerTTL)
	g.want(Caller{}, 4)
}

// Verifies: USSD-034, CHN-010.
// A rollout splits the callers as the api role says, each caller is asked
// for, and a failure or a candidate that cannot run puts nobody into it.
func TestRolloutSplitsTheCallers_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	in, out := Caller{UserHash: UserHash("in")}, Caller{UserHash: UserHash("out")}
	stable, trial := published{sequence: 1, build: build(t, "one")}, published{sequence: 2, build: build(t, "two")}
	g.api.set(func() { g.api.inTrial[in.UserHash] = true })
	g.api.publish(stable, &trial)
	for range 2 {
		g.want(in, 2)
		g.want(out, 1)
	}
	if n := g.api.count("GetManifest"); n != 4 {
		t.Errorf("%d questions for 4 callers of a rollout", n)
	}
	g.api.set(func() { g.api.down = true })
	g.want(in, 1)
	g.api.set(func() { g.api.down = false })
	g.clock.pass(retryAfter)
	g.want(in, 2)
	// The rollout ends: one answer serves everyone again.
	g.api.publish(trial, nil)
	g.want(out, 2)
	asked := g.api.count("GetManifest")
	if g.want(in, 2); g.api.count("GetManifest") != asked {
		t.Error("the answers after the rollout are not shared")
	}
	trial = published{sequence: 3, build: build(t, "one"), features: []string{"text.future.v9"}}
	g.api.publish(published{sequence: 2, build: build(t, "two")}, &trial)
	g.start()
	g.want(in, 2)
}

// Verifies: USSD-034.
// What was verified last serves without the api role until the update
// metadata or the control document expires.
func TestAPIRoleAwayUntilExpiry_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	g.api.set(func() { g.api.down = true })
	_, err := g.get(Caller{})
	g.wantCode(err, plxerr.TextSessionStateUnavailable)
	g.api.set(func() { g.api.down = false })
	g.clock.pass(retryAfter)
	first := g.want(Caller{}, 1)

	g.api.set(func() { g.api.down = true })
	g.clock.pass(20 * time.Hour)
	asked := g.api.count("GetManifest")
	for range 5 {
		if s := g.want(Caller{UserHash: UserHash("x")}, 1); s.Release != first.Release || s.Control.Expired() {
			t.Error("another release than the last verified one")
		}
	}
	if n := g.api.count("GetManifest") - asked; n != 1 {
		t.Errorf("%d calls to an api role that is away", n)
	}
	g.clock.pass(4 * time.Hour)
	_, err = g.get(Caller{})
	g.wantCode(err, plxerr.TextSessionStateUnavailable)
	if !errors.Is(err, updatemeta.ErrExpired) || !first.Control.Expired() {
		t.Errorf("error %v, want an expiry", err)
	}
	// Back with an expired timestamp, then with a fresh one.
	g.api.set(func() { g.api.down = false })
	g.api.direct(2, nil)
	g.clock.pass(retryAfter)
	_, err = g.get(Caller{})
	g.wantCode(err, plxerr.TextSessionStateUnavailable)
	g.api.publish(published{sequence: 1, build: build(t, "one")}, nil)
	g.clock.pass(retryAfter)
	g.want(Caller{}, 1)
}

// Verifies: USSD-034, USSD-033.
// A refusal of the runtime by any call drops everything it holds and is told
// once; it lasts until the api role accepts the runtime again.
func TestRefusalDropsEverything_USSD_033(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	s := g.want(Caller{}, 1)
	keys, err := NewChannelKeys(g.client, g.keys)
	if err != nil {
		t.Fatal(err)
	}
	g.api.addKey("k1", g.clock.now())
	if _, _, err := keys.SessionKey(context.Background(), testOrg, testApp); err != nil {
		t.Fatal(err)
	}
	g.api.set(func() { g.api.refuse = true })
	// The refused call is another package's.
	if _, _, err := keys.ConnectionSecrets(context.Background(), runtimepb.ConnectionKind_CONNECTION_KIND_ADAPTER, "c"); !errors.Is(err, ErrRefused) {
		t.Fatalf("error %v, want PLX-6309", err)
	}
	if g.revoked != 1 || g.releases.cache.size() != 0 || len(g.releases.channels) != 0 || len(keys.apps) != 0 {
		t.Errorf("revoked %d, %d releases, %d channels, %d keys", g.revoked, g.releases.cache.size(), len(g.releases.channels), len(keys.apps))
	}
	calls := g.api.count("ListEnvironments")
	for range 3 {
		_, err = g.get(Caller{})
		g.wantCode(err, plxerr.TextSessionStateUnavailable)
		if _, _, err = keys.SessionKey(context.Background(), testOrg, testApp); err == nil {
			t.Error("a key was given after the refusal")
		}
		g.clock.pass(retryAfter)
	}
	if n := g.api.count("ListEnvironments") - calls; n != 2 || g.revoked != 1 {
		t.Errorf("%d calls and %d notices while refused", n, g.revoked)
	}
	if s.Release.Sequence() != 1 {
		t.Error("the release a session holds is gone")
	}
	if err := g.client.Check(context.Background()); !errors.Is(err, ErrRefused) || g.client.Accepted() {
		t.Errorf("a refused runtime is accepted: %v", err)
	}
	g.api.set(func() { g.api.refuse = false })
	if g.clock.pass(retryAfter); g.client.Check(context.Background()) != nil || !g.client.Accepted() {
		t.Error("an enrolled runtime is not accepted")
	}
	g.want(Caller{}, 1)
	if _, _, err := keys.SessionKey(context.Background(), testOrg, testApp); err != nil {
		t.Error(err)
	}
	g.api.set(func() { g.api.refuse = true })
	g.clock.pass(answerTTL)
	_, err = g.get(Caller{})
	g.wantCode(err, plxerr.TextSessionStateUnavailable)
	if g.revoked != 2 {
		t.Errorf("%d notices after a second refusal", g.revoked)
	}
}

// Verifies: USSD-034.
// A place the runtime is not enrolled for is never asked about: the api role
// would refuse the call like a revoked runtime's.
func TestUnlistedPlacesAreNotAskedFor_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	g.want(Caller{}, 1)
	keys, err := NewChannelKeys(g.client, g.keys)
	if err != nil {
		t.Fatal(err)
	}
	for _, ref := range []Ref{
		{Organization: testOrg, App: testApp, Environment: "other", Channel: testChannel},
		{Organization: testOrg, App: "other", Environment: testEnv, Channel: testChannel},
		{Organization: "other", App: testApp, Environment: testEnv, Channel: testChannel},
	} {
		_, err := g.releases.For(context.Background(), ref, Caller{})
		g.wantCode(err, plxerr.TextReleaseUnavailable)
	}
	_, _, err = keys.SessionKey(context.Background(), testOrg, "other")
	g.wantCode(err, plxerr.TextReleaseUnavailable)
	if g.api.count("GetChannelKeys") != 0 || g.api.count("GetManifest") != 1 || g.revoked != 0 {
		t.Error("the api role was asked about a place it did not list")
	}
	if _, err := g.get(Caller{UserHash: "+251911234567"}); err == nil || strings.Contains(err.Error(), "251911234567") {
		t.Errorf("a number in place of a hash: %v", err)
	}
	g.start()
	g.api.set(func() { g.api.channel = nil })
	_, err = g.get(Caller{})
	g.wantCode(err, plxerr.TextReleaseUnavailable)
}

// Verifies: CHN-033, USSD-034.
// Callers that come together share the calls, the verification and the
// opening of a release.
func TestConcurrentCallersLoadOnce_CHN_033(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	gate := make(chan struct{})
	g.api.set(func() { g.api.gate = gate })
	const callers = 24
	got := make([]*Serving, callers)
	var wg sync.WaitGroup
	for i := range callers {
		wg.Go(func() {
			s, err := g.get(Caller{UserHash: UserHash(strconv.Itoa(i))})
			if err != nil {
				t.Error(err)
				return
			}
			got[i] = s
		})
	}
	bundles := 1 + len(build(t, "one").plugins)
	for g.api.count("GetBundle") < min(bundles, fetchers) {
		time.Sleep(time.Millisecond)
	}
	// One who gives up does not stop the work of the others.
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Millisecond)
	defer cancel()
	if _, err := g.releases.For(ctx, testRef, Caller{}); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("a caller without time: %v", err)
	}
	close(gate)
	wg.Wait()
	if t.Failed() {
		return
	}
	for _, s := range got {
		if s.Release != got[0].Release {
			t.Fatal("the release was opened twice")
		}
	}
	if m, b := g.api.count("GetManifest"), g.api.count("GetBundle"); m != 1 || b != bundles {
		t.Errorf("%d manifests and %d bundles for %d callers", m, b, callers)
	}
}

// Verifies: CHN-033.
// The cache holds the releases used last, up to the limit. One that is
// dropped goes on working and is fetched again, with its key, when needed.
func TestReleaseCacheIsBounded_CHN_033(t *testing.T) {
	t.Parallel()
	g := newRig(t, smallCache(2))
	var first *Serving
	for n := int64(1); n <= 4; n++ {
		g.api.publish(published{sequence: n, build: build(t, "one"), sealed: true}, nil)
		s := g.want(Caller{}, n)
		if first == nil {
			first = s
		}
		if size := g.releases.cache.size(); size > 2 {
			t.Fatalf("%d releases in memory", size)
		}
		g.clock.pass(answerTTL)
	}
	if first.Release.Sequence() != 1 || len(first.Release.Plugins()) == 0 {
		t.Error("a dropped release does not work any more")
	}
	if _, err := g.releases.Pinned(context.Background(), testRef, 3); err != nil {
		t.Error(err)
	}
	_, err := g.releases.Pinned(context.Background(), testRef, 1)
	g.wantCode(err, plxerr.TextReleaseUnavailable)
}

// Verifies: USSD-034.
// A forced rollback is served from what the runtime retains, for new callers
// and for sessions pinned to the later release, until it is withdrawn.
func TestForcedRollback_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	g.want(Caller{}, 1)
	g.api.publish(published{sequence: 2, build: build(t, "two")}, nil)
	g.clock.pass(answerTTL)
	g.want(Caller{}, 2)
	if s, err := g.releases.Pinned(context.Background(), testRef, 1); err != nil || s.Sequence != 1 {
		t.Fatalf("a session of release 1: %v", err)
	}
	back := func(d *controldoc.Document) {
		d.ForcedRollback = &controldoc.ForcedRollback{ReleaseID: "rel-1", ReleaseSequence: 1}
	}
	g.api.direct(2, back)
	g.releases.pollOnce(context.Background())
	s := g.want(Caller{}, 1)
	if to, ok := s.Control.ForcedRollback(); !ok || to != 1 {
		t.Errorf("rollback to %d, %v", to, ok)
	}
	_, err := g.releases.Pinned(context.Background(), testRef, 2)
	g.wantCode(err, plxerr.TextReleaseUnavailable)
	g.api.direct(3, nil)
	g.releases.pollOnce(context.Background())
	g.want(Caller{}, 2)
	// A new process does not retain release 1 and says so, as a device does.
	g.api.direct(4, back)
	g.start()
	g.want(Caller{}, 2)
	g.want(Caller{}, 2)
	if n := strings.Count(g.log.String(), "does not retain"); n != 1 {
		t.Errorf("the rollback that could not be followed is in the log %d times", n)
	}
}

// Verifies: USSD-034.
// The channels in use are polled, so that a switch acts without a caller who
// waits for it; after ten minutes without one they are not.
func TestControlDocumentsArePolled_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t, func(o *Options) { o.Poll = 2 * time.Millisecond })
	g.want(Caller{}, 1)
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	go func() { defer close(done); g.releases.Run(ctx) }()
	g.api.direct(2, func(d *controldoc.Document) {
		d.KillSwitches = []controldoc.KillSwitch{
			{Scope: controldoc.ScopePlugin, Target: "pay"},
			{Scope: controldoc.ScopePage, Target: "page-1"},
			{Scope: controldoc.ScopeActionGraph, Target: "graph-1"},
			{Scope: controldoc.ScopeFunction, Target: "rates.today"},
		}
		d.Flags = []controldoc.FlagValue{{Key: "fast", Type: controldoc.FlagBool, Default: "true"}}
		d.Holdout = &controldoc.Holdout{BasisPoints: 100, Salt: "s"}
	})
	for g.want(Caller{}, 1).Control.Version() != 2 {
		time.Sleep(time.Millisecond)
	}
	cancel()
	<-done
	c := g.want(Caller{}, 1).Control
	for _, tc := range []struct {
		name string
		got  bool
		want bool
	}{
		{"plugin", c.Killed("pay", ""), true},
		{"page", c.Killed("notes", "page-1"), true},
		{"action", c.Killed("notes", "page-2", "graph-2", "graph-1"), true},
		{"function", c.Kills(controldoc.ScopeFunction, "rates.today"), true},
		{"nothing", c.Killed("notes", "page-2", "graph-2"), false},
		{"another scope", c.Kills(controldoc.ScopeDataSource, "page-1"), false},
	} {
		if tc.got != tc.want {
			t.Errorf("%s: killed %v", tc.name, tc.got)
		}
	}
	if len(c.Flags()) != 1 || c.Holdout() == nil || len(c.Experiments()) != 0 {
		t.Errorf("flags %v, holdout %v", c.Flags(), c.Holdout())
	}
	g.clock.pass(idleAfter)
	asked := g.api.count("GetControl")
	g.releases.pollOnce(context.Background())
	if g.api.count("GetControl") != asked {
		t.Error("a channel nobody uses was polled")
	}
	g.clock.pass(24 * time.Hour)
	if g.releases.pollOnce(context.Background()); len(g.releases.channels) != 0 {
		t.Error("a channel that can serve nobody is kept")
	}
}

// Verifies: USSD-034.
// The switches of the manifest count beside those of the document.
func TestSwitchesOfTheManifest_USSD_034(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	g.api.publish(published{sequence: 1, build: build(t, "one"), kills: []string{"pay"}}, nil)
	if c := g.want(Caller{}, 1).Control; !c.Killed("pay", "") || c.Killed("notes", "") || c.AppKilled() {
		t.Error("the plugin's switch in the manifest is not seen")
	}
	g.api.publish(published{sequence: 1, build: build(t, "one"), appKill: true}, nil)
	g.clock.pass(answerTTL)
	if c := g.want(Caller{}, 1).Control; !c.AppKilled() || !c.Killed("notes", "") {
		t.Error("the app's switch in the manifest is not seen")
	}
}

// Verifies: SEC-052, USSD-034.
// A control document that is altered, for another channel or signed by
// another key gives no release to a new process and changes nothing for one
// that has a document. A channel without a document is served.
func TestControlDocumentIsVerified_SEC_052(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	good := g.api.document
	for name, tamper := range map[string]func(){
		"altered":         func() { g.api.set(func() { g.api.document = slices.Clone(good); flip(g.api.document) }) },
		"another channel": func() { g.api.direct(9, func(d *controldoc.Document) { d.Channel = "beta" }) },
		"another key": func() {
			own := g.api.control
			g.api.control = newSigner(t)
			g.api.direct(9, nil)
			g.api.control = own
		},
	} {
		g.api.set(func() { g.api.document = good })
		g.start()
		g.want(Caller{}, 1)
		tamper()
		g.clock.pass(staleAfter * defaultPoll)
		if v := g.want(Caller{}, 1).Control.Version(); v != 1 {
			t.Errorf("%s: control document %d is in force", name, v)
		}
		g.start()
		bundles := g.api.count("GetBundle")
		_, err := g.get(Caller{})
		if g.wantCode(err, plxerr.TextReleaseUnavailable); g.api.count("GetBundle") != bundles {
			t.Errorf("%s: bundles were fetched without a control document", name)
		}
	}
	g.api.set(func() { g.api.document = nil })
	g.start()
	if c := g.want(Caller{}, 1).Control; c.Version() != 0 || c.Expired() || c.Flags() != nil || c.Holdout() != nil || c.Experiments() != nil {
		t.Errorf("control %+v without a document", c)
	}
}

// Verifies: CHN-010.
// Releases that cannot run are remembered so that they are not judged again,
// but only so many, and the one that serves is never among those dropped.
func TestRefusedManifestsAreBounded_CHN_010(t *testing.T) {
	t.Parallel()
	g := newRig(t, smallCache(1))
	g.want(Caller{}, 1)
	for n := int64(2); n < 9; n++ {
		g.api.publish(published{sequence: n, build: build(t, "two"), features: []string{"text.future.v9"}}, nil)
		g.clock.pass(answerTTL)
		g.want(Caller{}, 1)
	}
	if n := len(g.releases.known(testRef).held); n > 2 {
		t.Errorf("%d manifests held", n)
	}
}

// Verifies: USSD-034.
// The outcomes are counted, and what a runtime cannot work without is asked
// for when it is built.
func TestOutcomesAreCounted_USSD_034(t *testing.T) {
	t.Parallel()
	reg := prometheus.NewRegistry()
	g := newRig(t, func(o *Options) { o.Registerer = reg })
	g.want(Caller{}, 1)
	g.api.set(func() { g.api.refuse = true })
	g.clock.pass(answerTTL)
	if _, err := g.get(Caller{}); err == nil {
		t.Error("a refused runtime serves")
	}
	if n := testutil.ToFloat64(g.releases.metrics.updates.WithLabelValues(outcomeOpened)); n != 1 {
		t.Errorf("%v releases opened", n)
	}
	if n := testutil.ToFloat64(g.releases.metrics.updates.WithLabelValues(outcomeRefused)); n != 1 {
		t.Errorf("%v refusals", n)
	}
	if n, err := testutil.GatherAndCount(reg, "plux_ussd_releases_cached"); err != nil || n != 1 {
		t.Errorf("%d gauges: %v", n, err)
	}
	if _, err := New(Options{Client: g.client, Keys: g.keys, Registerer: reg}); err == nil {
		t.Error("two runtimes share a registry")
	}
	if _, err := New(Options{}); err == nil {
		t.Error("releases without a client")
	}
	if _, err := NewClient(ClientOptions{BaseURL: g.api.url}); err == nil {
		t.Error("a client without a prover")
	}
	if _, err := NewChannelKeys(nil, g.keys); err == nil {
		t.Error("keys without a client")
	}
}

// Verifies: USSD-033.
// The package opens no file: decrypted bundles and keys have no way to a disk.
func TestPackageOpensNoFile_USSD_033(t *testing.T) {
	t.Parallel()
	files, err := filepath.Glob("*.go")
	if err != nil || len(files) < 8 {
		t.Fatalf("%d files, %v", len(files), err)
	}
	for _, name := range files {
		if strings.HasSuffix(name, "_test.go") {
			continue
		}
		f, err := parser.ParseFile(token.NewFileSet(), name, nil, parser.ImportsOnly)
		if err != nil {
			t.Fatal(err)
		}
		for _, i := range f.Imports {
			if p := strings.Trim(i.Path.Value, `"`); p == "os" || p == "io/ioutil" || p == "syscall" || strings.HasPrefix(p, "os/") {
				t.Errorf("%s imports %s", name, p)
			}
		}
	}
}
