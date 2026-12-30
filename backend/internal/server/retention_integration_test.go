// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/binary"
	"path/filepath"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/scheduler"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// The worker role ends the retention of what text channels leave behind: the
// scheduler deletes the user data that expired, and the hourly maintenance the
// records of SMS older than userData.retentionDays. What is younger stays.
//
// Verifies: SEC-162, CHN-016, USSD-030.
func TestWorkerSweepsTextChannels_SEC_162(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := governancetest.New(t)
	cfg := testConfig(t, base+"signing:\n  directory: \""+filepath.Join(t.TempDir(), "keys")+"\"\n")
	backend, err := BuildSigning(cfg)
	if err != nil {
		t.Fatal(err)
	}
	svc, err := BuildServices(ctx, cfg, w.DB, cache.NewMemory(nil), limits.Defaults(), backend, WorkDeps{Log: discard(), Signer: backend})
	if err != nil {
		t.Fatal(err)
	}
	days := limits.Defaults().Get(limits.UserDataRetentionDays)
	if err := w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
		for i, age := range []int64{days + 1, days - 1} {
			hash, id := bytes.Repeat([]byte{byte(i)}, 32), w.NewID(t)
			if _, err := tx.Exec(ctx, `INSERT INTO user_data (organization_id, app_id, environment_id, user_hash, collection, key_hash, key_id, record, version, size, updated_at, expires_at)
				VALUES ($1, $2, $3, $4, 'wallet/notes', $4, $5, '\x00', 1, 1, now() - make_interval(days => $6), now() - make_interval(days => $6) + make_interval(days => $7))`,
				w.Org, w.App, w.Envs["production"], hash, id, age, days); err != nil {
				return err //nolint:wrapcheck // a test
			}
			if _, err := tx.Exec(ctx, `INSERT INTO sms_messages (id, organization_id, app_id, environment_id, plugin, template, channel, adapter_id, state, segments, number_hash, key_id,
					next_attempt_at, expires_at, idempotency_key, created_at, updated_at)
				SELECT $1::uuid, $2, $3, $4, 'wallet', 'receipt', 'sms', $1::uuid, 'sent', 1, $5, $1::uuid, at, at, 'once', at, at FROM (SELECT now() - make_interval(days => $6) AS at) x`,
				id, w.Org, w.App, w.Envs["production"], hash, age); err != nil {
				return err //nolint:wrapcheck // a test
			}
		}
		return nil
	}); err != nil {
		t.Fatal(err)
	}

	// The leader lock is one for the whole database, which other tests with a
	// worker of their own use as well.
	o := schedulerOptions(svc, discard(), w.DB)
	own := sha256.Sum256([]byte(w.Org))
	o.LockKey = int64(binary.BigEndian.Uint64(own[:8]) >> 1) //nolint:gosec // 63 bits
	jobs, err := scheduler.New(o)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = jobs.Stop(context.Background()) })
	if ran, err := jobs.Step(ctx); err != nil || !ran {
		t.Fatalf("the scheduler ran: %t, %v", ran, err)
	}
	if err := (&maintenanceWorker{svc: svc, log: discard()}).Work(ctx, nil); err != nil {
		t.Fatal(err)
	}
	for _, table := range []string{"user_data", "sms_messages"} {
		var left, old int
		if err := w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
			return tx.QueryRow(ctx, `SELECT count(*), count(*) FILTER (WHERE updated_at < now() - make_interval(days => $1)) FROM `+table, days).Scan(&left, &old) //nolint:wrapcheck // a test
		}); err != nil {
			t.Fatal(err)
		}
		if left != 1 || old != 0 {
			t.Errorf("%s has %d rows, %d of them too old; want the one that is young enough", table, left, old)
		}
	}
}
