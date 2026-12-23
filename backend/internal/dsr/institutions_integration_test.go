// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package dsr_test

import (
	"context"
	"encoding/json"
	"net/http"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/dsr"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	authtest "github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
)

// institution gives the apps of a world a storage delegate for production
// and one for staging, and the service the way to them.
func (w *world) institution() (*delegatetest.Server, *userdata.Delegated) {
	w.t.Helper()
	server, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		w.t.Fatal(err)
	}
	w.t.Cleanup(server.Close)
	transport, err := server.Transport(10*time.Second, limits.Defaults().Get(limits.UserDataDelegateResponseBytes))
	if err != nil {
		w.t.Fatal(err)
	}
	delegated, err := userdata.NewDelegated(userdata.DelegatedOptions{
		Delegates: func(_ context.Context, _, app string) ([]userdata.Delegate, error) {
			return []userdata.Delegate{
				{EnvironmentID: "live", App: app, Environment: "production", Transport: transport},
				{EnvironmentID: "test", App: app, Environment: "staging", Transport: transport},
			}, nil
		},
		Limits: func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil },
	})
	if err != nil {
		w.t.Fatal(err)
	}
	w.options.Institutions = delegated
	if w.svc, err = dsr.NewService(w.options); err != nil {
		w.t.Fatal(err)
	}
	return server, delegated
}

// keep has an institution keep n records for a person.
func (w *world) keep(d *userdata.Delegated, x tenant, environment, user string, n int) {
	w.t.Helper()
	s, err := d.For(userdata.Scope{Organization: x.org, App: x.app, Environment: environment, User: user})
	if err != nil {
		w.t.Fatal(err)
	}
	for i := range n {
		if _, err := s.Put(context.Background(), "wallet/notes", textrt.Record{Key: strconv.Itoa(i), Value: json.RawMessage(`"kept"`)}); err != nil {
			w.t.Fatal(err)
		}
	}
}

// number reads one number as an organisation.
func (w *world) number(x tenant, sql string, args ...any) (n int) {
	w.t.Helper()
	if err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: x.org}, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, sql, args...).Scan(&n) //nolint:wrapcheck // a test
	}); err != nil {
		w.t.Fatal(err)
	}
	return n
}

// TestInstitutions_ExportAndErase_CHN_017 checks that a request about an end
// user reaches what the institution keeps in every environment as well as
// what Plux hosts, and that its answer is recorded without saying who the
// person is.
//
// Verifies: SEC-162, CHN-017.
func TestInstitutions_ExportAndErase_CHN_017(t *testing.T) {
	w := newWorld(t)
	ctx := context.Background()
	server, delegated := w.institution()
	const person, neighbour = "customer-4711", "customer-0815"
	subject := dsr.Subject{Kind: dsr.KindEndUser, ID: person, AppID: w.a.app}
	w.seedEndUser(w.a, person, 2, w.a.env)
	w.keep(delegated, w.a, "live", person, 3)
	w.keep(delegated, w.a, "test", person, 1)
	w.keep(delegated, w.a, "live", neighbour, 1)

	archive, err := w.svc.Export(ctx, w.a.admin, subject)
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		Sections map[string][]struct{ EnvironmentID, Collection, Key, Value string }
	}
	if err := json.Unmarshal(archive.JSON, &doc); err != nil {
		t.Fatal(err)
	}
	kept := doc.Sections[dsr.StorageDelegates]
	if archive.Rows != 6 || len(doc.Sections["user_data"]) != 2 || len(kept) != 4 || kept[0].Value != "kept" || kept[3].EnvironmentID != "test" {
		t.Errorf("the archive has %d rows, %d of them from the institution; want 6 and 4", archive.Rows, len(kept))
	}

	asked := func() int {
		return len(server.Requests(userdata.DelegateErase)) + len(server.Requests(userdata.DelegateExport))
	}
	before := asked()
	_, err = w.svc.Erase(ctx, w.b.admin, subject)
	wantCode(t, err, plxerr.SubjectNotFound)
	if _, err := w.svc.Erase(ctx, w.a.admin, dsr.Subject{Kind: dsr.KindDevice, ID: w.seedDevice(w.a)}); err != nil {
		t.Fatal(err)
	}
	if asked() != before {
		t.Error("the institution is asked for another organisation or for a device")
	}

	erased, err := w.svc.Erase(ctx, w.a.admin, subject)
	if want := []dsr.StoreCount{{Store: dsr.StorageDelegates, Rows: 4}, {Store: "user_data", Rows: 2}}; err != nil || !slices.Equal(erased.Erased, want) {
		t.Fatalf("the erasure is %+v, %v", erased, err)
	}
	request, err := w.svc.Get(ctx, w.a.admin, erased.RequestID)
	if err != nil || request.RowCount != 6 || len(request.Tombstones) != 2 {
		t.Errorf("the request is %+v, %v", request, err)
	}
	if again, err := w.svc.Erase(ctx, w.a.admin, subject); err != nil || !again.AlreadyErased {
		t.Errorf("a second erasure is %+v, %v", again, err)
	}
	if told := w.number(w.a, `SELECT (SELECT count(*) FROM audit_log a WHERE strpos(a::text, $1) > 0) + (SELECT count(*) FROM dsr_tombstones d WHERE strpos(d::text, $1) > 0)`, person); told != 0 {
		t.Errorf("%d records of the requests say who the person is", told)
	}
	if archive, err := w.svc.Export(ctx, w.a.admin, dsr.Subject{Kind: dsr.KindEndUser, ID: neighbour, AppID: w.a.app}); err != nil || archive.Rows != 1 {
		t.Errorf("another person has %d records, %v", archive.Rows, err)
	}
}

// TestInstitutions_Failure_CHN_017 checks that an institution that does not
// answer fails the request before Plux erased anything, that the answer of a
// part of its delegates is recorded all the same, and that repeating the
// erasure finishes it.
//
// Verifies: SEC-162, CHN-017.
func TestInstitutions_Failure_CHN_017(t *testing.T) {
	w := newWorld(t)
	ctx := context.Background()
	server, delegated := w.institution()
	const person = "customer-4711"
	subject := dsr.Subject{Kind: dsr.KindEndUser, ID: person, AppID: w.a.app}
	w.seedEndUser(w.a, person, 2, w.a.env)
	w.keep(delegated, w.a, "live", person, 3)
	w.keep(delegated, w.a, "test", person, 1)

	down := authtest.Status(http.StatusServiceUnavailable, "")
	server.Script(userdata.DelegateExport, down)
	_, err := w.svc.Export(ctx, w.a.admin, subject)
	wantCode(t, err, plxerr.UserDataDelegateFailed)
	server.Script(userdata.DelegateErase, down)
	_, err = w.svc.Erase(ctx, w.a.admin, subject)
	wantCode(t, err, plxerr.UserDataDelegateFailed)
	if err != nil && strings.Contains(err.Error(), person) {
		t.Error("the error says who the person is")
	}
	if n := w.number(w.a, `SELECT count(*) FROM user_data`); n != 2 {
		t.Errorf("Plux holds %d records after a failure, want both", n)
	}
	if n := w.number(w.a, `SELECT coalesce(sum(row_count), 0) FROM dsr_tombstones WHERE store = $1`, dsr.StorageDelegates); n != 1 {
		t.Errorf("the tombstones count %d records, want the one of staging", n)
	}
	if n := w.number(w.a, `SELECT count(*) FROM dsr_requests`); n != 0 {
		t.Errorf("%d requests are recorded as completed", n)
	}
	erased, err := w.svc.Erase(ctx, w.a.admin, subject)
	if want := []dsr.StoreCount{{Store: dsr.StorageDelegates, Rows: 3}, {Store: "user_data", Rows: 2}}; err != nil || !slices.Equal(erased.Erased, want) {
		t.Errorf("repeating the erasure gives %+v, %v", erased, err)
	}

	w.keep(delegated, w.a, "live", person, 5)
	w.budget = 300
	_, err = w.svc.Export(ctx, w.a.admin, subject)
	wantCode(t, err, plxerr.LimitExceeded)
}
