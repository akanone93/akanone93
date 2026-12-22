// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"context"
	"encoding/hex"
	"errors"
	"slices"
	"strings"
	"sync"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/rollout"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
)

// object is one stored object a test asks for.
type object struct {
	kind objects.Kind
	sum  []byte
}

// releaseObjects are the stored objects of a release.
type releaseObjects struct {
	app, plugin, sourceMap object
	// asset is an uploaded file a bundle of the release names, and files
	// are all they name.
	asset object
	files []object
}

// objectsOf names the stored objects of a release.
func (f *fixture) objectsOf(t *testing.T, sequence int64) releaseObjects {
	t.Helper()
	ctx := context.Background()
	rel, versions, err := f.rel.GetRelease(ctx, f.owner, f.app, sequence)
	if err != nil {
		t.Fatal(err)
	}
	out := releaseObjects{app: object{objects.KindBundle, mustHex(t, rel.AppBundleSHA256)}}
	for _, v := range versions {
		sum := mustHex(t, v.BundleSHA256)
		if v.PluginKey != "" {
			out.plugin = object{objects.KindBundle, sum}
		} else {
			out.sourceMap = object{objects.KindBundle, f.sourceMapOf(t, sum)}
		}
		b, err := bundle.ReadStructure(get(t, f, objects.KindBundle, sum))
		if err != nil {
			t.Fatal(err)
		}
		named, err := b.AssetHashes(limits.Defaults())
		if err != nil {
			t.Fatal(err)
		}
		for _, sum := range named {
			out.files = append(out.files, object{objects.KindAsset, sum[:]})
		}
	}
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		for _, o := range out.files {
			var uploaded bool
			if err := tx.QueryRow(ctx, `SELECT EXISTS (SELECT 1 FROM assets WHERE sha256 = $1)`, o.sum).Scan(&uploaded); err != nil {
				return err //nolint:wrapcheck // a test helper
			}
			if uploaded {
				out.asset = o
			}
		}
		return nil
	})
	if out.asset.sum == nil {
		t.Fatal("the release names no uploaded file")
	}
	return out
}

// sourceMapOf is the hash of a version's stored source map.
func (f *fixture) sourceMapOf(t *testing.T, bundleSum []byte) []byte {
	t.Helper()
	var sum []byte
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT source_map_sha256 FROM plugin_versions WHERE bundle_sha256 = $1 ORDER BY version LIMIT 1`, bundleSum).Scan(&sum) //nolint:wrapcheck // a test helper
	})
	if len(sum) != 32 {
		t.Fatal("the version has no source map")
	}
	return sum
}

// sql runs f in a transaction of the fixture's organisation.
func (f *fixture) sql(t *testing.T, run func(context.Context, pgx.Tx) error) {
	t.Helper()
	if err := f.db.InTx(context.Background(), storage.Tenant{OrganizationID: f.org}, run); err != nil {
		t.Fatal(err)
	}
}

// deviceIn is a registered device of an environment.
func (f *fixture) deviceIn(env string) device.Identity {
	return device.Identity{DeviceID: "01890000-0000-7000-8000-000000000001", OrganizationID: f.org, AppID: f.app, EnvironmentID: f.envs[env].ID}
}

// expectPublic checks which objects anyone may download.
func expectPublic(t *testing.T, svc *release.Service, when string, want bool, os ...object) {
	t.Helper()
	for _, o := range os {
		if got, err := svc.PublicObject(context.Background(), o.kind, o.sum); err != nil || got != want {
			t.Errorf("%s: %s/%x is public: %v (%v), want %v", when, o.kind, o.sum[:4], got, err, want)
		}
	}
}

// expectDevice checks which objects a device may download.
func expectDevice(t *testing.T, svc *release.Service, when string, d device.Identity, want bool, os ...object) {
	t.Helper()
	for _, o := range os {
		if got, err := svc.DeviceObject(context.Background(), d, o.kind, o.sum); err != nil || got != want {
			t.Errorf("%s: the device may have %s/%x: %v (%v), want %v", when, o.kind, o.sum[:4], got, err, want)
		}
	}
}

// expectPerson checks which objects a person may download.
func expectPerson(t *testing.T, svc *release.Service, who string, p auth.Principal, want bool, os ...object) {
	t.Helper()
	for _, o := range os {
		if got, err := svc.PersonObject(context.Background(), p, o.kind, o.sum); err != nil || got != want {
			t.Errorf("%s may have %s/%x: %v (%v), want %v", who, o.kind, o.sum[:4], got, err, want)
		}
	}
}

// setConfidential sets an environment's confidentialBundles setting.
func (f *fixture) setConfidential(t *testing.T, env, value string, version int64) {
	t.Helper()
	if _, err := f.sec.Set(context.Background(), f.owner, seccfg.Change{
		AppID: f.app, EnvironmentID: f.envs[env].ID, Profile: "standard", ExpectedVersion: version,
		Overrides: []byte(`{"confidentialBundles":"` + value + `"}`),
	}); err != nil {
		t.Fatal(err)
	}
}

// makeRelease releases the newest versions, or those chosen, in an
// environment.
func (f *fixture) makeRelease(t *testing.T, env string, chosen map[string]int64, opts ...release.CreateOption) release.Release {
	t.Helper()
	rel, diags, err := f.rel.CreateRelease(context.Background(), f.owner, f.app, f.envs[env].ID, chosen, "", opts...)
	if err != nil || diags.HasErrors() {
		t.Fatalf("CreateRelease: %v %v", err, diags)
	}
	return rel
}

// promote points an environment's production channel at a release and runs
// the worker's jobs.
func (f *fixture) promote(t *testing.T, env string, sequence int64) {
	t.Helper()
	if _, err := f.rel.PromoteRelease(context.Background(), f.owner, f.app, sequence, f.envs[env].ID, ""); err != nil {
		t.Fatal(err)
	}
	f.run(t)
}

// editText changes a message of the app and publishes the app bundle again.
func (f *fixture) editText(t *testing.T, to string) {
	t.Helper()
	ctx := context.Background()
	if _, _, err := f.docs.AcquireLock(ctx, f.owner, f.app, "", "edit", false); err != nil {
		t.Fatal(err)
	}
	en, err := f.docs.GetDocument(ctx, f.owner, f.app, "", "translations/en.json")
	if err != nil {
		t.Fatal(err)
	}
	changed := strings.Replace(string(en.Content), "Your schedule", to, 1)
	if _, err := f.docs.PutDocument(ctx, f.owner, f.app, "", "edit", en.Path, []byte(changed), en.Revision); err != nil {
		t.Fatal(err)
	}
	for _, id := range []string{"", f.loans} {
		if j := f.publish(t, id, false); j.State != release.StateSucceeded {
			t.Fatalf("publish %q: %+v", id, j)
		}
	}
}

// newAccessFixture is a fixture whose app and plugin are published once.
func newAccessFixture(t *testing.T, tweak func(*release.Options)) *fixture {
	t.Helper()
	f := newFixtureWith(t, "loan-calculator", limits.Set{}, tweak)
	for _, id := range []string{"", f.loans} {
		if j := f.publish(t, id, false); j.State != release.StateSucceeded {
			t.Fatalf("publish %q: %+v", id, j)
		}
	}
	return f
}

// Verifies: DEP-041, AST-001, AST-005, REL-024, SRV-022.
// Anyone may download what a release sealed in no environment names: its
// bundles and every file of their asset indexes, from the moment the
// release exists and from every replica. A version no release holds is for
// those who may read the app, and a source map is never among them.
func TestPublicObjectsAreThoseOfPlainReleases(t *testing.T) {
	t.Parallel()
	var opts release.Options
	f := newAccessFixture(t, func(o *release.Options) { opts = *o })
	other, err := release.NewService(opts)
	if err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()

	// Nothing is released yet: the versions' objects are nobody's but the
	// people's who may read the app.
	var app, asset object
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		app.kind, asset.kind = objects.KindBundle, objects.KindAsset
		if err := tx.QueryRow(ctx, `SELECT bundle_sha256 FROM plugin_versions WHERE plugin_id IS NULL`).Scan(&app.sum); err != nil {
			return err //nolint:wrapcheck // a test helper
		}
		return tx.QueryRow(ctx, `SELECT sha256 FROM assets WHERE deleted_at IS NULL LIMIT 1`).Scan(&asset.sum) //nolint:wrapcheck // a test helper
	})
	expectPublic(t, f.rel, "before a release", false, app, asset)
	expectDevice(t, f.rel, "before a release", f.deviceIn("development"), false, app, asset)
	expectPerson(t, f.rel, "the viewer", f.viewer, true, app, asset)

	rel := f.makeRelease(t, "development", nil)
	o := f.objectsOf(t, rel.Sequence)
	expectPublic(t, f.rel, "after the release", true, append(o.files, o.app, o.plugin)...)
	expectPublic(t, other, "from another replica", true, o.app, o.plugin, o.asset)
	expectPublic(t, f.rel, "a source map", false, o.sourceMap)
	expectDevice(t, f.rel, "a source map", f.deviceIn("development"), false, o.sourceMap)
	expectPerson(t, f.rel, "the owner of the source map", f.owner, false, o.sourceMap)

	// A hash nobody stored is nobody's, and a kind the route does not serve
	// names nothing.
	absent := object{objects.KindAsset, make([]byte, 32)}
	expectPublic(t, f.rel, "an absent object", false, absent, object{objects.KindExport, o.asset.sum})
	expectPerson(t, f.rel, "the owner", f.owner, false, absent, object{objects.KindExport, o.asset.sum})

	// A failing database refuses: it never makes an object public.
	cancelled, cancel := context.WithCancel(ctx)
	cancel()
	if public, err := f.rel.PublicObject(cancelled, o.asset.kind, o.asset.sum); err == nil || public {
		t.Errorf("without the database: %v %v", public, err)
	}
}

// Verifies: SEC-053, DEP-041, AST-001, REL-004.
// What a confidential release names is not public: its asset files go to
// the devices of its environment that would be given its content key, its
// plain bundle and the deltas to it to no device, and its sealed copies to
// anyone. That a release was made or delivered plain elsewhere does not
// change it.
func TestSealedReleaseObjects(t *testing.T) {
	t.Parallel()
	reg := &recipients{}
	f := newAccessFixture(t, func(o *release.Options) {
		reg.key = o.Recipients.(*recipients).key //nolint:errcheck // the fixture's own type
		o.Recipients = reg
	})
	f.setConfidential(t, "production", "required", 0)
	rel := f.makeRelease(t, "development", nil)
	o := f.objectsOf(t, rel.Sequence)
	expectPublic(t, f.rel, "in development alone", true, o.app, o.plugin, o.asset)
	prod := f.deviceIn("production")
	expectDevice(t, f.rel, "before its environment has the release", prod, false, o.app, o.asset)

	f.promote(t, "production", rel.Sequence)
	expectPublic(t, f.rel, "sealed in production", false, o.app, o.plugin, o.asset, o.sourceMap)
	expectDevice(t, f.rel, "an eligible device", prod, true, o.asset)
	expectDevice(t, f.rel, "an eligible device", prod, false, o.app, o.plugin, o.sourceMap)

	// The sealed copies are what the manifest names.
	m, err := f.rel.GetManifest(context.Background(), release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: f.envs["production"].ID, DeviceID: prod.DeviceID})
	if err != nil {
		t.Fatal(err)
	}
	for _, b := range []release.SignedBundle{m.Document.AppBundle, m.Document.Plugins[0].SignedBundle} {
		expectPublic(t, f.rel, "a sealed copy", true, object{objects.KindBundle, mustHex(t, strings.TrimPrefix(b.Hash, "sha256:"))})
	}

	// Another environment's device, another organisation's and one below the
	// level get nothing; a check that fails is a failure, not a refusal.
	expectDevice(t, f.rel, "a development device", f.deviceIn("development"), false, o.app, o.asset)
	stranger := prod
	stranger.OrganizationID = "01890000-0000-7000-8000-0000000000aa"
	expectDevice(t, f.rel, "another organisation's device", stranger, false, o.app, o.asset)
	for _, refusal := range []plxerr.Code{plxerr.ConfidentialKeyUnavailable, plxerr.DeviceRevoked, plxerr.ResourceNotFound} {
		reg.err = plxerr.New(refusal, "refused")
		expectDevice(t, f.rel, "refused with "+refusal.String(), prod, false, o.asset)
	}
	reg.err = errors.New("the registry is down")
	if ok, err := f.rel.DeviceObject(context.Background(), prod, o.asset.kind, o.asset.sum); err == nil || ok {
		t.Errorf("with the registry down: %v %v", ok, err)
	}
	reg.err = nil

	// Delivered plain in development, the device there gets its bundles.
	f.promote(t, "development", rel.Sequence)
	expectDevice(t, f.rel, "delivered plain in development", f.deviceIn("development"), true, o.app, o.plugin, o.asset)
	expectPublic(t, f.rel, "sealed in one environment of two", false, o.app, o.plugin, o.asset)

	// People read what they may read, sealed or not.
	expectPerson(t, f.rel, "the viewer", f.viewer, true, o.app, o.plugin, o.asset)
	nobody := f.viewer
	nobody.Permissions, nobody.AppPermissions, nobody.EnvPermissions = nil, nil, nil
	expectPerson(t, f.rel, "a member without permission", nobody, false, o.app, o.plugin, o.asset)
}

// Verifies: SEC-053, DEP-041.
// The confidentialBundles setting decides, whatever a release was made as:
// requiring it takes the objects of the environment's releases out of the
// public table in the transaction of the change, allowing it leaves those
// of the releases not made confidential, and turning it off gives them back.
func TestConfidentialSettingDecidesWhatIsPublic(t *testing.T) {
	t.Parallel()
	f := newAccessFixture(t, nil)
	rel := f.makeRelease(t, "production", nil)
	f.promote(t, "production", rel.Sequence)
	o := f.objectsOf(t, rel.Sequence)
	expectPublic(t, f.rel, "plain", true, o.app, o.plugin, o.asset)

	f.setConfidential(t, "production", "required", 0)
	expectPublic(t, f.rel, "once required, before anything is signed", false, o.app, o.plugin, o.asset)
	f.run(t)
	expectPublic(t, f.rel, "once required and signed", false, o.app, o.plugin, o.asset)

	f.setConfidential(t, "production", "optional", 1)
	expectPublic(t, f.rel, "a plain release where sealing is optional", true, o.app, o.plugin, o.asset)
	sealed := f.makeRelease(t, "production", nil, release.WithConfidential())
	expectPublic(t, f.rel, "the same versions in a confidential release beside it", true, o.app, o.plugin, o.asset)
	if !sealed.Confidential {
		t.Fatal("the release was not made confidential")
	}
	f.setConfidential(t, "production", "off", 2)
	expectPublic(t, f.rel, "with sealing off", true, o.app, o.plugin, o.asset)
}

// Verifies: SEC-053, REL-006, DEP-041.
// Rolling back reproduces a release in its environment, and is as sealed
// there as that environment requires.
func TestRollbackObjects(t *testing.T) {
	t.Parallel()
	f := newAccessFixture(t, nil)
	f.setConfidential(t, "production", "required", 0)
	first := f.makeRelease(t, "production", nil)
	f.promote(t, "production", first.Sequence)
	o := f.objectsOf(t, first.Sequence)
	f.editText(t, "Your repayment plan")
	second := f.makeRelease(t, "production", map[string]int64{"": 2, "loans": 2})
	f.promote(t, "production", second.Sequence)
	back, err := f.rel.RollbackRelease(context.Background(), f.owner, f.app, f.envs["production"].ID, "", first.Sequence, "")
	if err != nil {
		t.Fatal(err)
	}
	f.run(t)
	expectPublic(t, f.rel, "after the rollback", false, o.app, o.plugin, o.asset)
	expectDevice(t, f.rel, "after the rollback", f.deviceIn("production"), true, o.asset)
	m, err := f.rel.GetManifest(context.Background(), release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: f.envs["production"].ID, DeviceID: "d"})
	if err != nil || m.Document.ReleaseSequence != back.Sequence {
		t.Fatalf("the rolled-back manifest: %d %v", m.Document.ReleaseSequence, err)
	}
	expectPublic(t, f.rel, "the rollback's sealed copy", true, object{objects.KindBundle, mustHex(t, strings.TrimPrefix(m.Document.AppBundle.Hash, "sha256:"))})
}

// Verifies: REL-022, SEC-053, DEP-041.
// A delta is as public as the bundle it makes, whether it was computed
// before the release or after, and one to a sealed release's bundle is
// given to no device.
func TestDeltaObjects(t *testing.T) {
	t.Parallel()
	f := newAccessFixture(t, nil)
	first := f.makeRelease(t, "production", nil)
	f.promote(t, "production", first.Sequence)
	f.editText(t, "Your repayment plan")
	from := f.objectsOf(t, first.Sequence).app.sum
	var to []byte
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT bundle_sha256 FROM plugin_versions WHERE plugin_id IS NULL AND version = 2`).Scan(&to) //nolint:wrapcheck // a test helper
	})
	ctx := context.Background()
	d, found, err := f.rel.Delta(ctx, f.org, from, to)
	if err != nil || !found {
		t.Fatalf("Delta: %v %v", found, err)
	}
	early := object{objects.KindDelta, d.DeltaSha256}
	expectPublic(t, f.rel, "a delta to a version in no release", false, early)
	expectDevice(t, f.rel, "a delta to a version in no release", f.deviceIn("production"), false, early)
	expectPerson(t, f.rel, "the owner", f.owner, false, early)

	second := f.makeRelease(t, "production", map[string]int64{"": 2, "loans": 2})
	expectPublic(t, f.rel, "a delta computed before the release", true, early)
	back, found, err := f.rel.Delta(ctx, f.org, to, from)
	if err != nil || !found {
		t.Fatalf("Delta back: %v %v", found, err)
	}
	late := object{objects.KindDelta, back.DeltaSha256}
	expectPublic(t, f.rel, "a delta computed after the release", true, late)

	f.promote(t, "production", second.Sequence)
	expectDevice(t, f.rel, "delivered plain", f.deviceIn("production"), true, early, late)
	f.setConfidential(t, "production", "required", 0)
	expectPublic(t, f.rel, "once sealed", false, early, late)
	expectDevice(t, f.rel, "once sealed", f.deviceIn("production"), false, early, late)
}

// Verifies: REL-050, REL-080, DEP-041.
// The candidate of a rollout is delivered to its environment before any
// channel points at it, so a device there may download what it names.
func TestRolloutCandidateObjects(t *testing.T) {
	t.Parallel()
	w := newRolloutWorld(t)
	o := w.objectsOf(t, w.second.Sequence)
	expectDevice(t, w.rel, "before the rollout", w.deviceIn("production"), false, o.app)
	w.create(t, w.input(rollout.Stage{BasisPoints: 1000}))
	w.run(t)
	expectDevice(t, w.rel, "inside the rollout's environment", w.deviceIn("production"), true, o.app, o.plugin, o.asset)
}

// Verifies: REL-007, SEC-053, DEP-041.
// When retention deletes the only plain release that held a version, what
// it names stops being public with it, and the sealed release that still
// holds it keeps serving its own devices.
func TestPurgedReleaseObjects(t *testing.T) {
	t.Parallel()
	f := newAccessFixture(t, nil)
	plain := f.makeRelease(t, "development", nil)
	f.setConfidential(t, "production", "required", 0)
	sealed := f.makeRelease(t, "production", nil)
	f.promote(t, "production", sealed.Sequence)
	o := f.objectsOf(t, plain.Sequence)
	expectPublic(t, f.rel, "while a plain release holds it", true, o.app, o.asset)
	f.now = f.now.AddDate(0, 0, 91)
	if n, err := f.rel.PurgeReleases(context.Background(), f.org); err != nil || n != 1 {
		t.Fatalf("PurgeReleases: %d %v", n, err)
	}
	expectPublic(t, f.rel, "once only a sealed release holds it", false, o.app, o.asset)
	expectDevice(t, f.rel, "once only a sealed release holds it", f.deviceIn("production"), true, o.asset)
}

// Verifies: SRV-030, SEC-053, DEP-041.
// Two organisations that store the same bytes share an object, not a
// permission: neither reads through the other's release, and one that
// seals its own leaves the other's public.
func TestSharedObjectsOfTwoOrganizations(t *testing.T) {
	t.Parallel()
	f := newAccessFixture(t, nil)
	g := f.secondOrganization(t)
	ctx := context.Background()
	rel := f.makeRelease(t, "production", nil)
	o := f.objectsOf(t, rel.Sequence)
	expectPerson(t, f.rel, "the other organisation's owner", g.owner, true, o.asset) // their own upload of the same file
	expectPublic(t, f.rel, "one organisation's release", true, o.app, o.asset)

	f.setConfidential(t, "production", "required", 0)
	expectPublic(t, f.rel, "sealed by its only publisher", false, o.app, o.asset)

	for _, id := range []string{"", g.loans} {
		g.publish(t, id, false)
	}
	theirs := g.makeRelease(t, "production", nil)
	g.promote(t, "production", theirs.Sequence)
	shared := g.objectsOf(t, theirs.Sequence).asset
	expectPublic(t, f.rel, "published plain by the other organisation", true, shared)
	f.setConfidential(t, "production", "off", 1)
	f.setConfidential(t, "production", "required", 2)
	expectPublic(t, f.rel, "sealed again by the first", true, shared)

	// A principal is judged in the organisation they act in.
	expectPerson(t, f.rel, "the other organisation's owner", g.owner, false, f.objectsOf(t, rel.Sequence).app)
	if _, err := f.docs.ListPlugins(ctx, g.owner, f.app, storage.Cursor{}, 10); err == nil {
		t.Error("the other organisation reads the app's plugins")
	}
}

// secondOrganization is the fixture's twin: another organisation of the
// same installation with the same project, on the same services.
func (f *fixture) secondOrganization(t *testing.T) *fixture {
	t.Helper()
	ctx := context.Background()
	g := *f
	o, err := f.tenancy.CreateOrganization(ctx, auth.Identity{
		Kind: f.owner.Kind, ID: f.owner.ID, UserID: f.owner.UserID, Display: "Admin", SecondFactor: true, InstallationAdmin: true,
	}.WithStepUp(0), "globex", "Globex")
	if err != nil {
		t.Fatal(err)
	}
	g.org = o.ID
	if g.owner, err = f.auth.Resolve(ctx, auth.Identity{Kind: f.owner.Kind, ID: f.owner.ID, UserID: f.owner.UserID, Display: "Admin", SecondFactor: true}.WithStepUp(0), g.org); err != nil {
		t.Fatal(err)
	}
	g.viewer = g.owner
	a, err := f.tenancy.CreateApp(ctx, g.owner, "demo", "Demo")
	if err != nil {
		t.Fatal(err)
	}
	g.app = a.ID
	envs, err := f.tenancy.ListEnvironments(ctx, g.owner, g.app, tenancy.Page{Size: 10})
	if err != nil {
		t.Fatal(err)
	}
	g.envs = map[string]tenancy.Environment{}
	for _, e := range envs {
		g.envs[e.Key] = e
	}
	// The same asset files in a project that is not the same: the app's
	// name is another, so its app bundle is too.
	files := slices.Clone(projectOf(t, "loan-calculator"))
	for i, file := range files {
		if file.Path == "translations/en.json" {
			files[i] = document.File{Path: file.Path, Content: []byte(strings.Replace(string(file.Content), "Your schedule", "Globex schedule", 1))}
		}
	}
	if _, err := f.docs.Import(ctx, g.owner, g.app, "", "s", files); err != nil {
		t.Fatal(err)
	}
	plugins, err := f.docs.ListPlugins(ctx, g.owner, g.app, storage.Cursor{}, 10)
	if err != nil || len(plugins) != 1 {
		t.Fatalf("plugins: %v %v", plugins, err)
	}
	g.loans = plugins[0].ID
	return &g
}

// Verifies: SEC-053, DEP-041.
// Two environments that begin to seal at the same moment both count: the
// last plain release to go takes the objects with it.
func TestConcurrentSealingLeavesNothingPublic(t *testing.T) {
	t.Parallel()
	f := newAccessFixture(t, nil)
	a, b := f.makeRelease(t, "production", nil), f.makeRelease(t, "staging", nil)
	o := f.objectsOf(t, a.Sequence)
	if a.AppBundleSHA256 != b.AppBundleSHA256 {
		t.Fatal("the releases do not share their versions")
	}
	for round := range int64(3) {
		expectPublic(t, f.rel, "plain in both", true, o.app, o.asset)
		var wg sync.WaitGroup
		for _, env := range []string{"production", "staging"} {
			wg.Go(func() { f.setConfidential(t, env, "required", 2*round) })
		}
		wg.Wait()
		expectPublic(t, f.rel, "sealed in both", false, o.app, o.asset)
		for _, env := range []string{"production", "staging"} {
			f.setConfidential(t, env, "off", 2*round+1)
		}
	}
}

// Verifies: DEP-041, AST-001.
// A form of an uploaded file is the app's as the file is: the WebP copies
// made of an image go to whoever may read the asset.
func TestPersonReadsTheFormsOfAnAsset(t *testing.T) {
	t.Parallel()
	f := newAccessFixture(t, nil)
	var form string
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT v->>'sha256' FROM assets, jsonb_array_elements(variants) AS v WHERE deleted_at IS NULL LIMIT 1`).Scan(&form) //nolint:wrapcheck // a test helper
	})
	sum, err := hex.DecodeString(form)
	if err != nil {
		t.Fatal(err)
	}
	o := object{objects.KindAsset, sum}
	// Only the uploaded asset names it, not a published version.
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `DELETE FROM plugin_version_assets`)
		return err //nolint:wrapcheck // a test helper
	})
	expectPerson(t, f.rel, "the viewer", f.viewer, true, o)
	expectPublic(t, f.rel, "an uploaded file's form", false, o)
	reader := f.viewer
	reader.Permissions, reader.AppPermissions = nil, map[string][]auth.Permission{f.app: {auth.AppRead}}
	expectPerson(t, f.rel, "a principal with app.read on the app", reader, true, o)
	reader.AppPermissions = map[string][]auth.Permission{"01890000-0000-7000-8000-0000000000bb": {auth.AppRead, auth.PluginRead}}
	expectPerson(t, f.rel, "a principal of another app", reader, false, o)
}
