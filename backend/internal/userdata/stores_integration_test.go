// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata_test

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
)

// Verifies: CHN-015, CHN-017.
// The mode of the app decides who keeps a record. Changing it moves nothing,
// what the institution keeps is not in the database, and an app that has not
// chosen has no store.
func TestStores_Mode_CHN_017(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	i := newInstitution(t, delegatetest.Options{})
	delegated, err := userdata.NewDelegated(userdata.DelegatedOptions{Delegates: i.delegatesOf(w.envs[w.App]), Limits: i.limitsOf})
	if err != nil {
		t.Fatal(err)
	}
	stores, err := userdata.NewStores(w.store, delegated)
	if err != nil {
		t.Fatal(err)
	}
	scope := userdata.Scope{Organization: w.Org, App: w.App, Environment: w.envs[w.App], User: anna, Number: number}
	in := func(mode schema.UserDataMode) textrt.Store {
		s, err := stores.For(mode, scope)
		if err != nil {
			t.Fatal(err)
		}
		return s
	}
	put(t, in(schema.UserDataModePlux), "hosted", `1`, 0)
	put(t, in(schema.UserDataModeInstitution), "kept", `1`, 0)
	for mode, want := range map[schema.UserDataMode]string{schema.UserDataModePlux: "hosted", schema.UserDataModeInstitution: "kept"} {
		if got := keys(t, in(mode), "", 5); got != want {
			t.Errorf("in the mode %s the store holds %q, want %q", mode, got, want)
		}
	}
	if n := w.count(t, `SELECT count(*) FROM user_data`); n != 1 {
		t.Errorf("the database holds %d records, want the hosted one", n)
	}
	for _, mode := range []schema.UserDataMode{"", "both"} {
		_, err := stores.For(mode, scope)
		wantCode(t, err, plxerr.UserDataModeUnset)
	}
	if _, err := userdata.NewStores(w.store, nil); err == nil {
		t.Error("the choice is made with one store")
	}
}
