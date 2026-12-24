// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package dsr_test

import (
	"context"
	"strings"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/dsr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Where a person is signed in and what waits for their approval is exported and
// erased by the institution's identity of them, and nobody else's. The archive
// has neither the hash of the person nor the sealed summary.
//
// Verifies: SEC-162, USSD-028.
func TestApprovals_ExportAndErase_SEC_162(t *testing.T) {
	w := newWorld(t)
	ctx := context.Background()
	const customer, neighbour = "customer-1", "customer-2"
	w.seedEndUser(w.a, customer, 0)
	w.seedEndUser(w.b, customer, 0)
	for _, x := range []struct {
		at     tenant
		person string
	}{{w.a, customer}, {w.a, neighbour}, {w.b, customer}} {
		var hash []byte
		if err := w.db.InTx(ctx, storage.Tenant{OrganizationID: x.at.org}, func(ctx context.Context, tx pgx.Tx) error {
			var err error
			hash, err = w.options.PersonHash(ctx, dbgen.New(tx), x.at.org, x.at.app, x.person)
			return err //nolint:wrapcheck // a test
		}); err != nil || len(hash) != 32 {
			t.Fatalf("the hash of a person: %d bytes, %v", len(hash), err)
		}
		device := storage.MustUUID(w.id())
		w.exec(x.at.org, `INSERT INTO devices (id, organization_id, app_id, environment_id, platform, secret_hash) VALUES ($1, $2, $3, $4, 'android', '\x00')`,
			device, x.at.org, x.at.app, x.at.env)
		w.seedApproval(x.at, device, hash)
	}

	person := dsr.Subject{Kind: dsr.KindEndUser, ID: customer, AppID: w.a.app}
	archive, err := w.svc.Export(ctx, w.a.admin, person)
	if err != nil {
		t.Fatal(err)
	}
	text := string(archive.JSON)
	if archive.Rows != 2 || !strings.Contains(text, "provenUntil") || !strings.Contains(text, "transfer") {
		t.Errorf("the archive has %d rows, want one of each store", archive.Rows)
	}
	if strings.Contains(text, "sealed") || strings.Contains(strings.ToLower(text), "hash") {
		t.Error("the archive has the sealed summary or the hash of the person")
	}

	erased, err := w.svc.Erase(ctx, w.a.admin, person)
	if err != nil || len(erased.Erased) != 2 {
		t.Fatalf("the erasure is %+v, %v; want two stores", erased.Erased, err)
	}
	for _, table := range []string{"device_end_users", "inapp_approvals"} {
		for _, x := range []tenant{w.a, w.b} {
			if n := w.number(x, `SELECT count(*) FROM `+table); n != 1 {
				t.Errorf("%s has %d rows, want that of somebody else", table, n)
			}
		}
	}
}
