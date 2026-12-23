// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"bytes"
	"context"
	"crypto/ecdh"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"reflect"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/rollout"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
)

const (
	runtimeOne = "01f0c450-6c00-7000-8000-00000000f001"
	runtimeTwo = "01f0c450-6c00-7000-8000-00000000f002"
)

// enrolled stores two runtimes, whose keys the release service never reads.
func (f *fixture) enrolled(t *testing.T) {
	t.Helper()
	err := f.db.InTx(context.Background(), storage.Tenant{Scope: storage.ScopeInstallation}, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `INSERT INTO server_runtimes (id, name, created_by) VALUES ($1, 'one', 'a'), ($2, 'two', 'a')`, runtimeOne, runtimeTwo)
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
}

// released publishes the app and promotes its release to production.
func (f *fixture) released(t *testing.T) release.Release {
	t.Helper()
	ctx := context.Background()
	f.publish(t, "", false)
	f.publish(t, f.loans, false)
	rel, _, err := f.rel.CreateRelease(ctx, f.owner, f.app, f.envs["development"].ID, nil, "")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.rel.PromoteRelease(ctx, f.owner, f.app, rel.Sequence, f.envs["production"].ID, ""); err != nil {
		t.Fatal(err)
	}
	f.run(t)
	return rel
}

// asked is what a runtime asks about the production channel for a person.
func (f *fixture) asked(runtime string, key *ecdh.PublicKey, userHash string, held ...string) release.RuntimeRequest {
	return release.RuntimeRequest{
		RuntimeID: runtime, RuntimeName: "one", Agreement: key, OrganizationID: f.org, AppID: f.app, EnvironmentID: f.envs["production"].ID,
		Channel: "production", Held: held, UserHash: userHash,
	}
}

// hashOf reads the hash a manifest names a bundle with.
func hashOf(t *testing.T, b release.SignedBundle) []byte {
	t.Helper()
	return mustHex(t, strings.TrimPrefix(b.Hash, "sha256:"))
}

// Verifies: USSD-034, SEC-182.
// A runtime gets the manifest a device gets, byte for byte, with the whole
// configuration it pins. It is not sent again to a runtime that holds it, a
// channel with nothing published says so, and the channel of reconstructions
// is refused.
func TestRuntimeManifestIsTheOneOfADevice_USSD_034(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	f := newFixture(t)
	if m, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeOne, nil, "")); err != nil || !m.NoRelease || m.Varies {
		t.Fatalf("before the first release: %+v, %v", m, err)
	}
	f.now = f.now.Add(2 * time.Second)
	f.released(t)
	prod := f.envs["production"].ID
	plain, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeOne, nil, ""))
	if err != nil || plain.Config != nil || plain.ContentKey != nil {
		t.Fatalf("without a configuration: %+v, %v", plain, err)
	}
	if _, err := f.sec.Set(ctx, f.owner, seccfg.Change{AppID: f.app, EnvironmentID: prod, Profile: "standard", Overrides: []byte(`{"inactivityLockTimeout":60}`)}); err != nil {
		t.Fatal(err)
	}
	f.run(t)
	f.now = f.now.Add(2 * time.Second)

	device, err := f.rel.GetManifest(ctx, release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: prod, DeviceID: deviceID(1)})
	if err != nil {
		t.Fatal(err)
	}
	got, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeOne, nil, "", plain.ETag))
	if err != nil {
		t.Fatal(err)
	}
	if got.ETag != device.ETag || !bytes.Equal(got.Signed, device.Signed) || !reflect.DeepEqual(got.Signatures, device.Signatures) || got.Known || got.Varies {
		t.Errorf("the runtime's manifest %s is not the device's %s", got.ETag, device.ETag)
	}
	sum := sha256.Sum256(got.Config)
	if device.Document.Config == nil || device.Document.Config.SHA256 != "sha256:"+hex.EncodeToString(sum[:]) {
		t.Errorf("the configuration %s is not the one the manifest pins: %+v", got.Config, device.Document.Config)
	}
	again, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeOne, nil, "", plain.ETag, got.ETag))
	if err != nil || !again.Known || again.ETag != got.ETag || again.Signed != nil || again.Config != nil {
		t.Errorf("a held manifest: %+v, %v", again, err)
	}
	refused := f.asked(runtimeOne, nil, "")
	refused.Channel = tenancy.AuditChannelKey
	if _, err := f.rel.RuntimeManifest(ctx, refused); code(err) != plxerr.PermissionDenied {
		t.Errorf("the audit channel: %v", err)
	}
	unknown := f.asked(runtimeOne, nil, "")
	unknown.Channel = "nowhere"
	if _, err := f.rel.RuntimeManifest(ctx, unknown); code(err) != plxerr.ResourceNotFound {
		t.Errorf("an unknown channel: %v", err)
	}
}

// next ends a rollout, which leaves the channel with a newer release, and makes
// a candidate that is newer still.
func (w *rolloutWorld) next(t *testing.T, r rollout.Rollout) {
	t.Helper()
	if _, err := w.svc.Abort(context.Background(), w.owner, r.ID, "next"); err != nil {
		t.Fatal(err)
	}
	w.settle(t)
	var err error
	if w.second, _, err = w.rel.CreateRelease(context.Background(), w.owner, w.app, w.envs["development"].ID, map[string]int64{"": 2, "loans": 2}, ""); err != nil {
		t.Fatal(err)
	}
}

// Verifies: USSD-034, REL-050, REL-051.
// A rollout takes in the same people on a text channel as on devices, by the
// hash of the person, and the same ones each time. Nobody in particular is
// outside it, and so is everybody when it targets an attribute of devices.
func TestRuntimeRolloutSplitsPeopleAsDevices_USSD_034(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newRolloutWorld(t)
	serves := func(userHash, region string) (string, bool) {
		t.Helper()
		r := w.asked(runtimeOne, nil, userHash)
		r.Region = region
		m, err := w.rel.RuntimeManifest(ctx, r)
		if err != nil {
			t.Fatal(err)
		}
		return m.ETag, m.Varies
	}
	own, varies := serves("", "")
	if varies {
		t.Error("the answer varies before there is a rollout")
	}
	r := w.create(t, w.input(rollout.Stage{BasisPoints: 5000}))
	in := 0
	for i := range 60 {
		sum := sha256.Sum256(fmt.Appendf(nil, "person %d", i))
		person := hex.EncodeToString(sum[:])
		device, err := w.rel.GetManifest(ctx, release.ManifestRequest{
			OrganizationID: w.org, AppID: w.app, EnvironmentID: w.prod.ID, DeviceID: deviceID(i), Targeting: release.Targeting{OS: "android", UserHash: person},
		})
		if err != nil {
			t.Fatal(err)
		}
		got, varies := serves(person, "")
		if again, _ := serves(person, ""); again != got || !varies {
			t.Fatalf("person %d: %s, then %s; varies %v", i, got, again, varies)
		}
		if got != device.ETag {
			t.Fatalf("person %d gets %s by phone call and %s on a device", i, got, device.ETag)
		}
		if device.Document.ReleaseSequence == w.second.Sequence {
			in++
		}
	}
	if in < 15 || in > 45 {
		t.Errorf("%d of 60 people are in a rollout to half of them", in)
	}
	nobody, varies := serves("", "")
	if !varies || nobody == own {
		t.Errorf("nobody in particular: %s, varies %v; want the re-signed manifest of the channel", nobody, varies)
	}

	person := strings.Repeat("ab", sha256.Size)
	w.next(t, r)
	for rule, want := range map[string]bool{
		`{"attribute":"os","operator":"neq","value":"ios"}`:        false,
		`{"attribute":"build","operator":"lt","value":100000}`:     false,
		`{"attribute":"region","operator":"eq","value":"ET"}`:      true,
		`{"attribute":"region","operator":"notIn","value":["ET"]}`: false,
	} {
		in := w.input(rollout.Stage{BasisPoints: 10000, DurationSeconds: 3600})
		in.Rule = []byte(rule)
		r := w.create(t, in)
		outside, _ := serves("", "ET")
		if got, _ := serves(person, "ET"); (got != outside) != want {
			t.Errorf("%s: the person is inside %v, want %v", rule, got != outside, want)
		}
		w.next(t, r)
	}
}

// Verifies: SEC-053, USSD-033.
// The content key of a confidential release opens for the runtime it is
// wrapped for and for nobody else; what a device gets does not open for a
// runtime. The level the environment asks of devices is not asked of it. Its
// first delivery to each runtime is audited, before anything leaves, and the
// sealed bundles are given only in the environment that names them.
func TestRuntimeContentKey_SEC_053(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	key := func() *ecdh.PrivateKey {
		k, err := ecdh.P256().GenerateKey(rand.Reader)
		if err != nil {
			t.Fatal(err)
		}
		return k
	}
	device, one, two := key(), key(), key()
	reg := &recipients{key: device.PublicKey()}
	f := newFixtureWith(t, "loan-calculator", limits.Set{}, func(o *release.Options) {
		o.Crypter = o.Signer.(signing.Crypter)
		o.Recipients = reg
	})
	f.enrolled(t)
	prod, dev := f.envs["production"].ID, f.envs["development"].ID
	if _, err := f.sec.Set(ctx, f.owner, seccfg.Change{AppID: f.app, EnvironmentID: prod, Profile: "strict", Overrides: []byte(`{"confidentialBundles":"required"}`)}); err != nil {
		t.Fatal(err)
	}
	rel := f.released(t)
	served, err := f.rel.GetManifest(ctx, release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: prod, DeviceID: runtimeOne})
	if err != nil {
		t.Fatal(err)
	}
	doc := served.Document
	// The device is below the level from now on.
	reg.err = plxerr.New(plxerr.ConfidentialKeyUnavailable, "below the level")

	m, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeOne, one.PublicKey(), ""))
	if err != nil || m.ContentKey == nil {
		t.Fatalf("no content key: %v", err)
	}
	info := bundle.RuntimeKeyInfo(runtimeOne, doc.App, doc.Environment, doc.ReleaseSequence)
	content, err := bundle.UnwrapContentKey(*m.ContentKey, one, info)
	if err != nil {
		t.Fatal(err)
	}
	sealed, err := f.rel.RuntimeBundle(ctx, f.org, prod, hashOf(t, doc.AppBundle))
	if err != nil {
		t.Fatal(err)
	}
	plain, err := bundle.Decrypt(sealed, content)
	if err != nil {
		t.Fatalf("the key does not open the bundle: %v", err)
	}
	if h, err := bundle.HashOf(plain); err != nil || hex.EncodeToString(h[:]) != rel.AppBundleSHA256 {
		t.Errorf("another bundle was sealed: %v", err)
	}
	for name, open := range map[string]func() ([]byte, error){
		"another runtime's key": func() ([]byte, error) { return bundle.UnwrapContentKey(*m.ContentKey, two, info) },
		"a device with the same key": func() ([]byte, error) {
			return bundle.UnwrapContentKey(*m.ContentKey, one, bundle.KeyInfo(runtimeOne, doc.App, doc.Environment, doc.ReleaseSequence))
		},
		"a runtime with a device's key": func() ([]byte, error) { return bundle.UnwrapContentKey(*served.ContentKey, device, info) },
	} {
		if _, err := open(); err == nil {
			t.Errorf("%s opens the content key", name)
		}
	}

	// A bundle is given by the manifests of the environment.
	if _, err := f.rel.PromoteRelease(ctx, f.owner, f.app, rel.Sequence, dev, ""); err != nil {
		t.Fatal(err)
	}
	f.run(t)
	inPlain, err := f.rel.GetManifest(ctx, release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: dev, DeviceID: runtimeOne})
	if err != nil {
		t.Fatal(err)
	}
	appPlain := hashOf(t, inPlain.Document.AppBundle)
	if !bytes.Equal(appPlain, mustHex(t, rel.AppBundleSHA256)) {
		t.Fatalf("the development environment delivers %x, not the plain bundle", appPlain)
	}
	for name, tc := range map[string]struct {
		env string
		sum []byte
		ok  bool
	}{
		"the plain bundle where it is sealed": {prod, appPlain, false},
		"the plain bundle where it is plain":  {dev, appPlain, true},
		"the sealed bundle in another":        {dev, hashOf(t, doc.AppBundle), false},
		"a sealed plugin":                     {prod, hashOf(t, doc.Plugins[0].SignedBundle), true},
		"a bundle nobody has":                 {prod, make([]byte, sha256.Size), false},
		"no hash":                             {prod, []byte("x"), false},
		"no environment":                      {"production", appPlain, false},
		"an environment of nobody":            {runtimeOne, appPlain, false},
	} {
		if data, err := f.rel.RuntimeBundle(ctx, f.org, tc.env, tc.sum); tc.ok != (err == nil && len(data) > 0) || !tc.ok && code(err) != plxerr.ResourceNotFound {
			t.Errorf("%s: %d bytes, %v", name, len(data), err)
		}
	}

	// Each runtime's first delivery is audited, and no later one.
	if _, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeOne, one.PublicKey(), "")); err != nil {
		t.Fatal(err)
	}
	if known, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeTwo, two.PublicKey(), "", m.ETag)); err != nil || known.ContentKey != nil {
		t.Errorf("a held manifest came with a key: %v", err)
	}
	if _, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeTwo, two.PublicKey(), "")); err != nil {
		t.Fatal(err)
	}
	var actors []string
	err = f.db.InTx(ctx, storage.Tenant{OrganizationID: f.org}, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := tx.Query(ctx, `SELECT actor_id FROM audit_log WHERE action = $1 AND target_id = $2 ORDER BY sequence`, string(audit.RuntimeContentKeyDelivered), rel.ID)
		if err != nil {
			return err
		}
		actors, err = pgx.CollectRows(rows, pgx.RowTo[string])
		return err
	})
	if err != nil || !reflect.DeepEqual(actors, []string{runtimeOne, runtimeTwo}) {
		t.Errorf("audited deliveries: %v, %v", actors, err)
	}

	// Without its audit entry the key does not leave.
	unknown := f.asked("01f0c450-6c00-7000-8000-00000000f00f", one.PublicKey(), "")
	if m, err := f.rel.RuntimeManifest(ctx, unknown); err == nil || m.ContentKey != nil {
		t.Error("a runtime nobody enrolled got a key")
	}
	if _, err := f.rel.RuntimeManifest(ctx, f.asked(runtimeOne, nil, "")); err == nil || code(err) == plxerr.ServerRuntimeRefused {
		t.Errorf("a runtime without an agreement key: %v", err)
	}
}
