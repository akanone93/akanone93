// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"context"
	"encoding/hex"
	"errors"
	"slices"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
)

// forget takes from the database what a server of the version before does
// not write: the organisation is as an upgrade finds it.
func (f *fixture) forget(t *testing.T) {
	t.Helper()
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		for _, statement := range []string{
			`DELETE FROM public_grants`, `DELETE FROM release_environments`, `DELETE FROM plugin_version_assets`,
			`UPDATE plugin_versions SET assets_recorded_at = NULL`, `UPDATE object_access SET enforced_at = NULL`,
		} {
			if _, err := tx.Exec(ctx, statement); err != nil {
				return err //nolint:wrapcheck // a test helper
			}
		}
		return nil
	})
}

// recorded lists everything the fixture's organisation has recorded about
// who may have which object.
func (f *fixture) recorded(t *testing.T) []string {
	t.Helper()
	var out []string
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := tx.Query(ctx, `
			SELECT 'names ' || plugin_version_id || ' ' || encode(sha256, 'hex') FROM plugin_version_assets
			UNION ALL SELECT 'recorded ' || id FROM plugin_versions WHERE assets_recorded_at IS NOT NULL
			UNION ALL SELECT 'goes ' || release_id || ' ' || environment_id || ' delivered=' || delivered || ' sealed=' || sealed FROM release_environments
			UNION ALL SELECT 'public ' || kind || ' ' || encode(sha256, 'hex') || ' by ' || coalesce(g.plugin_version_id, g.release_id)
			            FROM public_objects o JOIN public_grants g ON g.id = o.grant_id`)
		if err != nil {
			return err //nolint:wrapcheck // a test helper
		}
		out, err = pgx.CollectRows(rows, pgx.RowTo[string])
		return err //nolint:wrapcheck // a test helper
	})
	slices.Sort(out)
	return out
}

// outage is a store whose reads can fail: all of them, or those of one
// object, which is then as good as gone.
type outage struct {
	objects.Store
	down    bool
	missing string
}

func (o *outage) Get(ctx context.Context, key string) ([]byte, objects.Info, error) {
	if o.down {
		return nil, objects.Info{}, errors.New("the store is down")
	}
	if key == o.missing {
		return nil, objects.Info{}, objects.ErrNotFound
	}
	return o.Store.Get(ctx, key) //nolint:wrapcheck // a test double
}

// Verifies: DEP-041, AST-001, SEC-053, DEP-030.
// An installation upgraded with releases of its own serves every object as
// before until the worker has recorded what each names and where it goes.
// The record then is exactly the one publishing writes, for plain and
// sealed releases alike, and the enforcement starts for every replica and
// survives a restart.
func TestRecordObjectAccessOfAnUpgradedInstallation(t *testing.T) {
	t.Parallel()
	var opts release.Options
	f := newAccessFixture(t, func(o *release.Options) { opts = *o })
	start := func() *release.Service {
		t.Helper()
		svc, err := release.NewService(opts)
		if err != nil {
			t.Fatal(err)
		}
		return svc
	}
	ctx := context.Background()
	first := f.makeRelease(t, "development", nil)
	f.promote(t, "development", first.Sequence)
	f.setConfidential(t, "production", "required", 0)
	f.promote(t, "production", first.Sequence)
	f.editText(t, "Your repayment plan")
	second := f.makeRelease(t, "development", map[string]int64{"": 2, "loans": 2})
	from, to := f.objectsOf(t, first.Sequence), f.objectsOf(t, second.Sequence)
	if _, found, err := f.rel.Delta(ctx, f.org, from.app.sum, to.app.sum); err != nil || !found {
		t.Fatalf("Delta: %v %v", found, err)
	}
	want := f.recorded(t)
	f.forget(t)

	// Two replicas of the new version start.
	one, two := start(), start()
	secret := object{objects.KindBundle, from.app.sum}
	for name, svc := range map[string]*release.Service{"one": one, "two": two} {
		if enforced, err := svc.ObjectAccessEnforced(ctx); err != nil || enforced {
			t.Fatalf("replica %s enforces before anything is recorded: %v %v", name, enforced, err)
		}
		expectPublic(t, svc, "before the record is complete", true, secret, from.asset, to.app)
	}

	done, err := one.RecordObjectAccess(ctx, f.org)
	if err != nil || done.Versions != 4 || done.Releases != 2 || len(done.Unreadable) != 0 {
		t.Fatalf("RecordObjectAccess = %+v, %v; want 4 versions and 2 releases", done, err)
	}
	if got := f.recorded(t); !slices.Equal(got, want) {
		t.Errorf("the record of the stored releases is not the one publishing wrote:\n%v\nwant\n%v", got, want)
	}
	expectPublic(t, one, "recorded and not yet enforced", true, secret)

	// Running again changes nothing.
	if done, err := two.RecordObjectAccess(ctx, f.org); err != nil || done.Versions != 0 || done.Releases != 0 {
		t.Errorf("a second run = %+v, %v; want nothing to do", done, err)
	}
	if started, err := two.EnforceObjectAccess(ctx); err != nil || !started {
		t.Fatalf("EnforceObjectAccess: %v %v", started, err)
	}
	if started, err := one.EnforceObjectAccess(ctx); err != nil || started {
		t.Errorf("a second EnforceObjectAccess: %v %v, want no change", started, err)
	}
	for name, svc := range map[string]*release.Service{"the first replica": one, "the second replica": two, "a restarted replica": start()} {
		expectPublic(t, svc, name, false, secret, from.sourceMap)
		expectPublic(t, svc, name, true, to.app, to.plugin)
		expectDevice(t, svc, name, f.deviceIn("production"), true, from.asset)
		expectDevice(t, svc, name, f.deviceIn("production"), false, secret)
	}
}

// Verifies: DEP-041, SEC-053.
// A store that does not answer leaves the record incomplete and says so,
// and the next run goes on from there. A bundle that is gone is reported
// and its files stay private; it does not hold up the others.
func TestRecordObjectAccessWithAFailingStore(t *testing.T) {
	t.Parallel()
	store := &outage{}
	f := newAccessFixture(t, func(o *release.Options) { store.Store, o.Objects = o.Objects, store })
	rel := f.makeRelease(t, "development", nil)
	o := f.objectsOf(t, rel.Sequence)
	f.forget(t)
	ctx := context.Background()

	store.down = true
	if done, err := f.rel.RecordObjectAccess(ctx, f.org); err == nil {
		t.Fatalf("with the store down: %+v, want a failure", done)
	}
	if got := f.recorded(t); len(got) != 0 {
		t.Errorf("with the store down the record holds %v", got)
	}

	key, err := objects.Key(objects.KindBundle, hex.EncodeToString(o.app.sum))
	if err != nil {
		t.Fatal(err)
	}
	store.down, store.missing = false, key
	done, err := f.rel.RecordObjectAccess(ctx, f.org)
	if err != nil || done.Versions != 2 || len(done.Unreadable) != 1 {
		t.Fatalf("RecordObjectAccess = %+v, %v; want 2 versions, one unreadable", done, err)
	}
	if _, err := f.rel.EnforceObjectAccess(ctx); err != nil {
		t.Fatal(err)
	}
	expectPublic(t, f.rel, "the version that could be read", true, o.plugin)
	named := 0
	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT count(*) FROM plugin_version_assets WHERE plugin_version_id = $1`, done.Unreadable[0]).Scan(&named) //nolint:wrapcheck // a test helper
	})
	if named != 0 {
		t.Errorf("the version that could not be read names %d files", named)
	}
	if _, err := f.rel.RecordObjectAccess(ctx, "not an identifier"); err == nil {
		t.Error("a malformed organisation was accepted")
	}
}

// Verifies: DEP-030, DEP-041, SRV-007.
// During a rolling upgrade a server of the version before publishes and
// releases without a record. The next signature completes it, so the
// release's devices are not refused, and the worker finds what no
// signature follows.
func TestReleasesOfAnOlderReplicaAreRecorded(t *testing.T) {
	t.Parallel()
	f := newAccessFixture(t, nil)
	rel := f.makeRelease(t, "production", nil)
	o := f.objectsOf(t, rel.Sequence)
	f.forget(t)
	ctx := context.Background()
	if _, err := f.rel.EnforceObjectAccess(ctx); err != nil {
		t.Fatal(err)
	}
	expectPublic(t, f.rel, "released by an older replica", false, o.app, o.asset)
	f.promote(t, "production", rel.Sequence)
	expectPublic(t, f.rel, "once signed", true, o.app, o.plugin, o.asset)

	f.sql(t, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `DELETE FROM public_grants`)
		return err //nolint:wrapcheck // a test helper
	})
	expectPublic(t, f.rel, "without its grant", false, o.app)
	if _, err := f.rel.RecordObjectAccess(ctx, f.org); err != nil {
		t.Fatal(err)
	}
	expectPublic(t, f.rel, "once the worker has settled it", true, o.app, o.plugin, o.asset)
}
