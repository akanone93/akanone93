// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package storage_test

import (
	"context"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
)

// objectAccessMigration is the version that brings the record of who may
// download a stored object.
const objectAccessMigration = 74

// Verifies: DEP-030, DEP-041.
// A fresh installation enforces who may download a stored object from its
// first start. One upgraded with a published version does not, until the
// worker has recorded what it names, and the row-level security of the
// versions is as strict after the migration as before.
func TestObjectAccessEnforcementStarts(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	enforced := func(db *storage.DB) bool {
		t.Helper()
		got, err := dbgen.New(db.Pool()).ObjectAccessEnforced(ctx)
		if err != nil {
			t.Fatal(err)
		}
		return got
	}
	if !enforced(storagetest.Open(t)) {
		t.Error("a fresh installation does not enforce who may download an object")
	}

	all, err := storage.LoadMigrations(storage.Migrations())
	if err != nil {
		t.Fatal(err)
	}
	db := storagetest.OpenWith(t, all[:objectAccessMigration-1])
	const app, env = "01a0c450-6c00-7000-8000-0000000000a1", "01a0c450-6c00-7000-8000-0000000000e1"
	err = db.InTx(ctx, storage.Tenant{OrganizationID: orgA}, func(ctx context.Context, tx pgx.Tx) error {
		for _, statement := range []string{
			`INSERT INTO organizations (id, key, name) VALUES ('` + orgA + `', 'acme', 'Acme')`,
			`INSERT INTO apps (id, organization_id, key, name) VALUES ('` + app + `', '` + orgA + `', 'demo', 'Demo')`,
			`INSERT INTO environments (id, organization_id, app_id, key, name) VALUES ('` + env + `', '` + orgA + `', '` + app + `', 'production', 'Production')`,
			`INSERT INTO plugin_versions (id, organization_id, app_id, plugin_key, version, bundle_sha256, bundle_size, signature, key_id, algorithm,
				environment_id, source_snapshot_id, sources, published_by_kind, published_by_id, published_by)
			 VALUES ('01a0c450-6c00-7000-8000-0000000000f1', '` + orgA + `', '` + app + `', '', 1, decode(repeat('ab', 32), 'hex'), 1, '\x00', 'k', 'Ed25519',
				'` + env + `', '01a0c450-6c00-7000-8000-0000000000d1', '{}', 'user', 'u', 'U')`,
		} {
			if _, err := tx.Exec(ctx, statement); err != nil {
				return err //nolint:wrapcheck // a test
			}
		}
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	if err := db.MigrateSchema(ctx, all); err != nil {
		t.Fatal(err)
	}
	if enforced(db) {
		t.Error("an installation with unrecorded versions enforces, and would refuse its own devices")
	}
	var forced bool
	if err := db.Pool().QueryRow(ctx, `SELECT relforcerowsecurity FROM pg_class WHERE oid = 'plugin_versions'::regclass`).Scan(&forced); err != nil || !forced {
		t.Errorf("plugin_versions forces row-level security: %v (%v)", forced, err)
	}
	var seen int
	if err := db.Pool().QueryRow(ctx, `SELECT count(*) FROM plugin_versions`).Scan(&seen); err != nil || seen != 0 {
		t.Errorf("without an organisation %d versions are visible (%v)", seen, err)
	}
	for _, want := range []int64{1, 0} {
		if n, err := dbgen.New(db.Pool()).EnforceObjectAccess(ctx); err != nil || n != want {
			t.Errorf("EnforceObjectAccess changed %d rows (%v), want %d", n, err, want)
		}
	}
	if !enforced(db) {
		t.Error("the enforcement did not start")
	}
}
