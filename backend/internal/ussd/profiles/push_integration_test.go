// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package profiles_test

import (
	"context"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// Verifies: USSD-029, CHN-021.
//
// Only somebody who said yes in an environment may be pushed to there. The api
// role asks within the organization and the sender within the ussd role, and
// the transaction sees afterwards what it saw before.
func TestWhoMayBePushedTo_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.save(t, w.person("a", "production"), textrt.Profile{Locale: "am", Consent: textrt.ConsentGranted})
	w.save(t, w.person("b", "production"), textrt.Profile{Locale: "am", Consent: textrt.ConsentRefused})
	role := storagetest.AsRole(t, w.DB, "plux_ussd")
	for name, as := range map[string]struct {
		db     *storage.DB
		tenant storage.Tenant
	}{
		"api":    {w.DB, storage.Tenant{OrganizationID: w.Org}},
		"sender": {role, storage.Tenant{Scope: storage.ScopeUSSD}},
	} {
		for _, c := range []struct {
			digit, environment string
			want               bool
		}{{"a", "production", true}, {"b", "production", false}, {"c", "production", false}, {"a", "staging", false}} {
			at := w.person(c.digit, c.environment)
			var got bool
			var after storage.Tenant
			err := as.db.InTx(t.Context(), as.tenant, func(ctx context.Context, tx pgx.Tx) (err error) {
				if got, err = (profiles.PushConsents{}).MayPush(ctx, tx, push.Scope{Organization: at.Organization, App: at.App, Environment: at.Environment}, at.Person); err != nil {
					return err
				}
				after, err = storage.TenantOf(ctx, tx)
				return err
			})
			if err != nil {
				t.Fatalf("%s: %v", name, err)
			}
			if got != c.want || after != as.tenant {
				t.Errorf("%s: person %s in %s may be pushed to: %t, want %t; the transaction is left as %+v", name, c.digit, c.environment, got, c.want, after)
			}
		}
	}
}
