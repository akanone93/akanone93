// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"bytes"
	"context"
	"log/slog"
	"path/filepath"
	"strings"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/config"
	"github.com/nightCode42/plux3/backend/internal/jobs"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
)

// upgraded is an installation upgraded with a published version whose
// access was not recorded: its configuration, database, object store and
// services.
type upgraded struct {
	cfg    *config.Config
	db     *storage.DB
	store  objects.Store
	shared cache.Cache
	svc    *Services
}

func newUpgraded(t *testing.T) *upgraded {
	t.Helper()
	ctx := context.Background()
	u := &upgraded{db: storagetest.Open(t), shared: cache.NewMemory(nil)}
	const org, app, env = "01a0c450-6c00-7000-8000-00000000000a", "01a0c450-6c00-7000-8000-0000000000a1", "01a0c450-6c00-7000-8000-0000000000e1"
	err := u.db.InTx(ctx, storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		for _, statement := range []string{
			`INSERT INTO organizations (id, key, name) VALUES ('` + org + `', 'acme', 'Acme')`,
			`INSERT INTO apps (id, organization_id, key, name) VALUES ('` + app + `', '` + org + `', 'demo', 'Demo')`,
			`INSERT INTO environments (id, organization_id, app_id, key, name) VALUES ('` + env + `', '` + org + `', '` + app + `', 'production', 'Production')`,
			`INSERT INTO plugin_versions (id, organization_id, app_id, plugin_key, version, bundle_sha256, bundle_size, signature, key_id, algorithm,
				environment_id, source_snapshot_id, sources, published_by_kind, published_by_id, published_by)
			 VALUES ('01a0c450-6c00-7000-8000-0000000000f1', '` + org + `', '` + app + `', '', 1, decode(repeat('ab', 32), 'hex'), 1, '\x00', 'k', 'Ed25519',
				'` + env + `', '01a0c450-6c00-7000-8000-0000000000d1', '{}', 'user', 'u', 'U')`,
			`UPDATE object_access SET enforced_at = NULL`,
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
	u.cfg = testConfig(t, base+"signing:\n  directory: \""+filepath.Join(t.TempDir(), "keys")+"\"\n")
	backend, err := BuildSigning(u.cfg)
	if err != nil {
		t.Fatal(err)
	}
	if u.store, err = objects.NewFilesystem(t.TempDir(), ""); err != nil {
		t.Fatal(err)
	}
	if u.svc, err = BuildServices(ctx, u.cfg, u.db, u.shared, limits.Defaults(), backend, WorkDeps{Log: discard(), Objects: u.store}); err != nil {
		t.Fatal(err)
	}
	return u
}

// Verifies: DEP-041, SEC-053, DEP-030, SRV-024.
// The worker's job records what the stored versions of every organisation
// name, reports a bundle that cannot be read, and only then starts the
// enforcement; interrupted, it starts nothing.
func TestObjectAccessJobStartsTheEnforcement(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	u := newUpgraded(t)
	workers := jobs.NewWorkers()
	if periodic := ObjectAccessJobs(workers, u.svc, nil); len(periodic) != 1 || workers.Len() != 1 {
		t.Fatalf("jobs = %d, workers = %d", len(periodic), workers.Len())
	}
	if (RecordObjectAccess{}).Kind() != "objects.access" || (RecordObjectAccess{}).InsertOpts().Queue != jobs.QueueMaintenance {
		t.Error("the job is not on the maintenance queue")
	}
	if ObjectAccessJobs(workers, &Services{}, nil) != nil {
		t.Error("a process without releases records them")
	}
	enforced := func(when string, want bool) {
		t.Helper()
		if got, err := u.svc.Releases.ObjectAccessEnforced(ctx); err != nil || got != want {
			t.Errorf("%s: enforced %v (%v), want %v", when, got, err, want)
		}
	}

	var said bytes.Buffer
	w := &objectAccessWorker{svc: u.svc, log: slog.New(slog.NewTextHandler(&said, nil))}
	stopped, stop := context.WithCancel(ctx)
	stop()
	if err := w.Work(stopped, nil); err == nil {
		t.Error("an interrupted run reports success")
	}
	enforced("after an interrupted run", false)
	if err := w.Work(ctx, nil); err != nil {
		t.Fatalf("Work: %v", err)
	}
	enforced("once every version is recorded", true)
	if out := said.String(); !strings.Contains(out, "cannot be read") || !strings.Contains(out, "versions=1") || !strings.Contains(out, "served only to who may have them") {
		t.Errorf("the job said %s", out)
	}
	said.Reset()
	if err := w.Work(ctx, nil); err != nil || said.Len() != 0 {
		t.Errorf("with nothing left to do: %v, said %s", err, said.String())
	}
}
