// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"bytes"
	"context"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// Verifies: USSD-036.
// The manifest of an app that hands off names what to dial once an active
// code leads to it, is signed again when the code changes, and names
// nothing without one.
func TestManifestDialling_USSD_036(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	ctx := context.Background()
	prod := f.envs["production"]
	if _, _, err := f.docs.AcquireLock(ctx, f.owner, f.app, "", "edit", false); err != nil {
		t.Fatal(err)
	}
	app, err := f.docs.GetDocument(ctx, f.owner, f.app, "", "app.json")
	if err != nil {
		t.Fatal(err)
	}
	changed := bytes.Replace(app.Content, []byte("{"), []byte(`{"channels":{"ussd":{"handoff":true}},`), 1)
	if _, err := f.docs.PutDocument(ctx, f.owner, f.app, "", "edit", app.Path, changed, app.Revision); err != nil {
		t.Fatal(err)
	}
	for _, id := range []string{"", f.loans} {
		if j := f.publish(t, id, true); j.State != release.StateSucceeded {
			t.Fatalf("publish %q: %+v", id, j)
		}
	}
	rel, _, err := f.rel.CreateRelease(ctx, f.owner, f.app, f.envs["development"].ID, nil, "")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.rel.PromoteRelease(ctx, f.owner, f.app, rel.Sequence, prod.ID, ""); err != nil {
		t.Fatal(err)
	}
	f.run(t)
	manifest := func() release.SignedManifest {
		t.Helper()
		m, err := f.rel.GetManifest(ctx, release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: prod.ID})
		if err != nil {
			t.Fatal(err)
		}
		return m.Document
	}
	if got := manifest().Ussd; got != nil {
		t.Fatalf("without a code: %+v", got)
	}
	change := func(sql string, args ...any) {
		t.Helper()
		err := f.db.InTx(ctx, storage.Tenant{OrganizationID: f.org}, func(ctx context.Context, tx pgx.Tx) error {
			if _, err := tx.Exec(ctx, sql, args...); err != nil {
				return err //nolint:wrapcheck // a test
			}
			return f.rel.RoutesChanged(ctx, tx, f.org, prod.ID)
		})
		if err != nil {
			t.Fatal(err)
		}
		f.run(t) //nolint:contextcheck // the harness takes the context of the test
	}
	const code = "01a0c450-6c00-7010-8000-000000000847"
	change(`INSERT INTO short_codes (id, organization_id, code, country, state, proof, proven_at, created_by)
		VALUES ($1, $2, '847', 'KE', 'active', 'operator', now(), 't')`, code, f.org)
	change(`INSERT INTO short_code_routes (id, short_code_id, organization_id, kind, app_id, environment_id)
		VALUES (gen_random_uuid(), $1, $2, 'root', $3, $4)`, code, f.org, f.app, prod.ID)
	if got := manifest().Ussd; got == nil || got.Dial != "*847#" || len(got.Pages) != 0 {
		t.Fatalf("with an active code: %+v", got)
	}
	change(`UPDATE short_codes SET state = 'refused' WHERE id = $1`, code)
	if got := manifest().Ussd; got != nil {
		t.Fatalf("once the code is refused: %+v", got)
	}
}
