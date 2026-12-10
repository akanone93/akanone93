// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package function_test

import (
	"bytes"
	"context"
	"crypto/rand"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// newUUID is a fresh UUIDv7.
func newUUID(t *testing.T) string {
	t.Helper()
	u, err := uuid7.NewGenerator(time.Now, rand.Reader).New()
	if err != nil {
		t.Fatal(err)
	}
	return u.String()
}

// pairDevSession adds a live dev session of the world's app in env with
// deviceID paired to it, and returns the session's id.
func (w *world) pairDevSession(t *testing.T, env, deviceID string) string {
	t.Helper()
	now := time.Now()
	session := storage.MustUUID(newUUID(t))
	err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: w.org}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if _, err := q.InsertDevSession(ctx, dbgen.InsertDevSessionParams{
			ID: session, OrganizationID: storage.MustUUID(w.org), AppID: storage.MustUUID(w.app),
			EnvironmentID: storage.MustUUID(w.envs[env]), EnvironmentKey: env,
			CreatedByUser: "u", CreatedByKind: "user", CreatedByID: "u", CreatedBy: "u",
			CreatedAt: storage.Timestamp(now.Add(-time.Minute)), ExpiresAt: storage.Timestamp(now.Add(time.Hour)), Kind: "studio",
		}); err != nil {
			return err //nolint:wrapcheck // test setup
		}
		_, err := q.InsertDevSessionDevice(ctx, dbgen.InsertDevSessionDeviceParams{
			ID: storage.MustUUID(newUUID(t)), OrganizationID: storage.MustUUID(w.org), SessionID: session, DeviceID: deviceID,
			DpopThumbprint: "thumb", Name: "phone", Platform: "android", RuntimeVersion: "0.0.1", PairedAt: storage.Timestamp(now),
		})
		return err //nolint:wrapcheck // test setup
	})
	if err != nil {
		t.Fatal(err)
	}
	return storage.ID(session)
}

// exec runs one statement in the world's organisation.
func (w *world) exec(t *testing.T, sql string, args ...any) {
	t.Helper()
	err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: w.org}, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, sql, args...)
		return err //nolint:wrapcheck // test setup
	})
	if err != nil {
		t.Fatal(err)
	}
}

// Verifies: FN-020, FN-006, DEV-003.
// A device that has paired with a dev session of its app and environment may
// run a version deployed there that no release pins, also after the session
// ended, so a kept app calls its functions with Studio closed (ADR-0087
// Revision, ADR-0118, build log row 430); a device that never paired, another
// app's environment and a production environment may not.
func TestDevPinnedForADevSessionDeviceOutsideProduction_FN_020(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t, nil, nil)
	v := w.deployed(t, "development", fnName, declaredKV)
	phone := device.Identity{DeviceID: newUUID(t), OrganizationID: w.org, AppID: w.app, EnvironmentID: w.envs["development"]}

	if _, found, err := w.svc.DevPinned(ctx, phone, fnName, v.Version); err != nil || found {
		t.Fatalf("a device in no dev session: %v %v", found, err)
	}

	session := w.pairDevSession(t, "development", phone.DeviceID)
	pin, found, err := w.svc.DevPinned(ctx, phone, fnName, v.Version)
	if err != nil || !found || !bytes.Equal(pin.ModuleSHA256, v.ModuleSHA256) || pin.Placement != v.Placement {
		t.Fatalf("a device of a live dev session: %+v %v %v", pin, found, err)
	}
	if _, found, err := w.svc.DevPinned(ctx, phone, fnName, v.Version+1); err != nil || found {
		t.Errorf("a version not deployed: %v %v", found, err)
	}
	stranger := phone
	stranger.DeviceID = newUUID(t)
	if _, found, err := w.svc.DevPinned(ctx, stranger, fnName, v.Version); err != nil || found {
		t.Errorf("a device outside the session: %v %v", found, err)
	}
	elsewhere := phone
	elsewhere.AppID = w.otherApp
	elsewhere.EnvironmentID = w.otherEnvs["development"]
	if _, found, err := w.svc.DevPinned(ctx, elsewhere, fnName, v.Version); err != nil || found {
		t.Errorf("the same device for another app: %v %v", found, err)
	}

	w.exec(t, `UPDATE environments SET production = true WHERE id = $1`, w.envs["development"])
	if _, found, err := w.svc.DevPinned(ctx, phone, fnName, v.Version); err != nil || found {
		t.Errorf("a production environment: %v %v", found, err)
	}
	w.exec(t, `UPDATE environments SET production = false WHERE id = $1`, w.envs["development"])

	// The session ends (Studio closed): its devices are unpaired, and the kept
	// app still calls its functions.
	w.exec(t, `UPDATE dev_sessions SET ended_at = now() WHERE id = $1`, session)
	w.exec(t, `UPDATE dev_session_devices SET revoked_at = now() WHERE session_id = $1`, session)
	if _, found, err := w.svc.DevPinned(ctx, phone, fnName, v.Version); err != nil || !found {
		t.Errorf("after the session ended: %v %v", found, err)
	}

	if _, _, err := w.svc.DevPinned(ctx, device.Identity{OrganizationID: w.org, AppID: "nope", EnvironmentID: w.envs["development"]}, fnName, 1); code(err) != plxerr.InvalidFormat {
		t.Errorf("a malformed app: %v", err)
	}
}
