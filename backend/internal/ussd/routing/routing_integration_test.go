// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing_test

import (
	"context"
	"encoding/json"
	"errors"
	"reflect"
	"slices"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// drafts is a project every app of a test has.
type drafts struct{}

// DraftFiles returns a project with one plugin on the channel, airtime.
func (drafts) DraftFiles(context.Context, pgx.Tx, string) (fstest.MapFS, error) {
	return fstest.MapFS{
		"plugins/airtime/plugin.json":          {Data: []byte(`{"channels":{"ussd":{"enabled":true}}}`)},
		"plugins/airtime/pages/buy.page.json":  {Data: []byte(`{"route":"airtime/buy"}`)},
		"plugins/airtime/pages/scan.page.json": {Data: []byte(`{"route":"airtime/scan","channels":{"ussd":{"exclude":true}}}`)},
		"plugins/cards/plugin.json":            {Data: []byte(`{}`)},
	}, nil
}

// fixture is a world with the service and a resolver on its clock.
type fixture struct {
	*governancetest.World
	svc *routing.Service
	res *routing.Resolver
	ctx context.Context
	// admin is the installation administrator.
	admin auth.Identity
	// adapter serves the codes the fixture connects.
	adapter string
	// changed collects the environments the service told of.
	changed []string
}

// newFixture builds the world; codesPerOrg tightens the registry when it is
// not zero.
func newFixture(t *testing.T, codesPerOrg int64) *fixture {
	t.Helper()
	w := governancetest.New(t)
	f := &fixture{World: w, ctx: context.Background(), admin: w.Owner.Identity, adapter: w.NewID(t)}
	var err error
	f.svc, err = routing.New(routing.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Drafts: drafts{}, Now: w.Clock,
		Changed: func(_ context.Context, _ pgx.Tx, _, environment string) error {
			f.changed = append(f.changed, environment)
			return nil
		},
		Limits: func(ctx context.Context, tx pgx.Tx, org string) (limits.Set, error) {
			set, err := w.Limits(ctx, tx, org)
			if err == nil && codesPerOrg > 0 {
				set, err = set.Tighten(limits.UssdShortCodesPerOrganization, limits.ScopeOrganization, codesPerOrg)
			}
			return set, err //nolint:wrapcheck // a test
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	if f.res, err = routing.NewResolver(w.DB, w.Log, w.Clock); err != nil {
		t.Fatal(err)
	}
	f.exec(t, `INSERT INTO ussd_adapters (id, organization_id, name, profile, kind, created_by, updated_by)
		VALUES ($1, $2, 'gateway', 'simulator', 'simulator', 'test', 'test')`, f.adapter, w.Org)
	return f
}

// other creates a second organisation and returns its owner.
func (f *fixture) other(t *testing.T) auth.Principal {
	t.Helper()
	o, err := f.Tenancy.CreateOrganization(f.ctx, f.admin, "globex", "Globex")
	if err != nil {
		t.Fatal(err)
	}
	p, err := f.Auth.Resolve(f.ctx, f.admin, o.ID)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

// register registers a code in Kenya and gives it to the fixture's adapter.
func (f *fixture) register(t *testing.T, code string) routing.ShortCode {
	t.Helper()
	c, err := f.svc.Register(f.ctx, f.Owner, code, "KE", "the bank's code")
	if err != nil {
		t.Fatal(err)
	}
	f.exec(t, `UPDATE short_codes SET adapter_id = $2 WHERE id = $1`, c.ID, f.adapter)
	return c
}

// active registers a code and takes it into service.
func (f *fixture) active(t *testing.T, code string) routing.ShortCode {
	t.Helper()
	c := f.register(t, code)
	if _, err := f.svc.Confirm(f.ctx, f.admin, c.ID, "contract 12"); err != nil {
		t.Fatal(err)
	}
	c, err := f.svc.Decide(f.ctx, f.admin, c.ID, true, "")
	if err != nil {
		t.Fatal(err)
	}
	return c
}

// route sets the routes of a code.
func (f *fixture) route(t *testing.T, in routing.Routes) routing.Routes {
	t.Helper()
	out, err := f.svc.SetRoutes(f.ctx, f.Owner, in)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// exec changes the organisation's rows directly.
func (f *fixture) exec(t *testing.T, sql string, args ...any) {
	t.Helper()
	if err := f.Tx(f.ctx, func(ctx context.Context, tx pgx.Tx) error {
		tag, err := tx.Exec(ctx, sql, args...)
		if err == nil && tag.RowsAffected() == 0 {
			return errors.New("no row changed")
		}
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
}

// dial resolves a dial through the fixture's adapter.
func (f *fixture) dial(code, sub string) (routing.Target, error) {
	return f.res.Resolve(f.ctx, routing.Dial{Adapter: f.adapter, Code: code, SubCode: sub}) //nolint:wrapcheck // a test
}

// target is the fixture's app in an environment.
func (f *fixture) target(env string) routing.AppTarget {
	return routing.AppTarget{App: f.App, Environment: env}
}

// ref is the same app as the data plane names it.
func (f *fixture) ref(env string) routing.AppRef {
	return routing.AppRef{Organization: f.Org, App: f.App, Environment: f.Envs[env]}
}

// wantCode checks the code of a refusal.
func wantCode(t *testing.T, err error, want plxerr.Code, what string) {
	t.Helper()
	if code, ok := plxerr.CodeOf(err); !ok || code != want {
		t.Fatalf("%s: %v, want %s", what, err, want)
	}
}

// number is the one-time number of a challenge.
func number(c routing.Challenge) string {
	return strings.TrimSuffix(c.Dial[strings.LastIndex(c.Dial, "*")+1:], "#")
}

// wrong is a number that is not the challenge's.
func wrong(c routing.Challenge) string {
	n := []byte(number(c))
	n[0] = '0' + (n[0]-'0'+1)%10
	return string(n)
}

// Verifies: USSD-012, SEC-100.
// A code goes from unproven over the operator's confirmation to active, and
// only then serves; each step is for the person it names, happens once and is
// audited.
func TestLifeCycle_USSD_012(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c := f.register(t, "847")
	if c.State != routing.StateUnproven || c.OrganizationID != f.Org || c.Proof != "" {
		t.Fatalf("a registered code = %+v", c)
	}
	_, err := f.dial("847", "")
	wantCode(t, err, plxerr.ShortCodeUnavailable, "a dial of an unproven code")
	_, err = f.svc.Decide(f.ctx, f.admin, c.ID, true, "")
	wantCode(t, err, plxerr.OwnershipProofFailed, "approving an unproven code")
	_, err = f.svc.Confirm(f.ctx, f.Manager.Identity, c.ID, "contract 12")
	wantCode(t, err, plxerr.PermissionDenied, "a confirmation by a member")
	_, err = f.svc.Confirm(f.ctx, f.admin, c.ID, "")
	wantCode(t, err, plxerr.InvalidFormat, "a confirmation without a reference")

	if c, err = f.svc.Confirm(f.ctx, f.admin, c.ID, "contract 12"); err != nil || c.State != routing.StateProven || c.Proof != routing.ProofOperator || !c.ProvenAt.Equal(f.Now) {
		t.Fatalf("a confirmed code = %+v, %v", c, err)
	}
	_, err = f.dial("847", "")
	wantCode(t, err, plxerr.ShortCodeUnavailable, "a dial of a code that waits for approval")
	_, err = f.svc.Decide(f.ctx, f.Manager.Identity, c.ID, true, "")
	wantCode(t, err, plxerr.PermissionDenied, "a decision by a member")
	_, err = f.svc.Confirm(f.ctx, f.admin, c.ID, "contract 13")
	wantCode(t, err, plxerr.RevisionConflict, "a second confirmation")
	_, err = f.svc.StartProof(f.ctx, f.Owner, c.ID)
	wantCode(t, err, plxerr.RevisionConflict, "a proof of a proven code")

	if c, err = f.svc.Decide(f.ctx, f.admin, c.ID, true, ""); err != nil || c.State != routing.StateActive || !c.DecidedAt.Equal(f.Now) {
		t.Fatalf("an approved code = %+v, %v", c, err)
	}
	_, err = f.svc.Decide(f.ctx, f.admin, c.ID, false, "a mistake")
	wantCode(t, err, plxerr.RevisionConflict, "a second decision")
	f.route(t, routing.Routes{ShortCodeID: c.ID, App: ptr(f.target("production"))})
	got, err := f.dial("847", "")
	if err != nil || got.Kind != routing.KindApp || got.App != f.ref("production") {
		t.Fatalf("a dial of an active code = %+v, %v", got, err)
	}

	if err := f.svc.Release(f.ctx, f.Owner, c.ID); err != nil {
		t.Fatal(err)
	}
	_, err = f.svc.GetRoutes(f.ctx, f.Owner, c.ID)
	wantCode(t, err, plxerr.ResourceNotFound, "the routes of a released code")
	wantCode(t, f.svc.Release(f.ctx, f.Owner, c.ID), plxerr.ResourceNotFound, "a second release")
	for _, action := range []audit.Action{
		audit.ShortCodeRegistered, audit.ShortCodeConfirmed, audit.ShortCodeApproved, audit.ShortCodeRoutesSet, audit.ShortCodeReleased,
	} {
		rows := f.Audit(t, action)
		if len(rows) != 1 || rows[0].TargetID != c.ID || !strings.Contains(rows[0].Detail, "847 in KE") || strings.Contains(rows[0].Detail, "contract") {
			t.Errorf("%s = %+v", action, rows)
		}
	}
}

// Verifies: USSD-012.
// A refusal needs a reason and frees the code for its owner.
func TestDecide_Refusal_USSD_012(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c := f.register(t, "847")
	if _, err := f.svc.Confirm(f.ctx, f.admin, c.ID, "contract 12"); err != nil {
		t.Fatal(err)
	}
	_, err := f.svc.Decide(f.ctx, f.admin, c.ID, false, "")
	wantCode(t, err, plxerr.InvalidFormat, "a refusal without a note")
	if c, err = f.svc.Decide(f.ctx, f.admin, c.ID, false, "the contract is of another bank"); err != nil || c.State != routing.StateRefused || c.DecisionNote == "" {
		t.Fatalf("a refused code = %+v, %v", c, err)
	}
	if rows := f.Audit(t, audit.ShortCodeRefused); len(rows) != 1 || strings.Contains(rows[0].Detail, "another bank") {
		t.Errorf("the refusal's entry = %+v", rows)
	}
	_, err = f.dial("847", "")
	wantCode(t, err, plxerr.ShortCodeUnavailable, "a dial of a refused code")
	if _, err := f.svc.Register(f.ctx, f.other(t), "847", "KE", ""); err != nil {
		t.Errorf("the owner of a code that was refused to another: %v", err)
	}
}

// Verifies: USSD-012, SEC-100.
// An organisation sees and changes its own codes only, and learns that a code
// is taken but not by whom; the same code in another country is another code.
func TestTenancy_USSD_012(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c, other := f.active(t, "847"), f.other(t)
	_, err := f.svc.Register(f.ctx, other, "847", "KE", "")
	wantCode(t, err, plxerr.ShortCodeConflict, "a code of another organisation")
	for _, secret := range []string{f.Org, "acme", "Acme"} {
		if strings.Contains(err.Error(), secret) {
			t.Errorf("the conflict names the holder: %v", err)
		}
	}
	theirs, err := f.svc.Register(f.ctx, other, "847", "TZ", "")
	if err != nil {
		t.Fatalf("the code in another country: %v", err)
	}
	list, err := f.svc.List(f.ctx, other, storage.Cursor{}, 10)
	if err != nil || len(list) != 1 || list[0].ID != theirs.ID {
		t.Fatalf("the other organisation lists %+v, %v", list, err)
	}

	_, err = f.svc.GetRoutes(f.ctx, other, c.ID)
	wantCode(t, err, plxerr.ResourceNotFound, "reading another's routes")
	_, err = f.svc.SetRoutes(f.ctx, other, routing.Routes{ShortCodeID: c.ID, App: ptr(f.target("production"))})
	wantCode(t, err, plxerr.ResourceNotFound, "changing another's routes")
	_, err = f.svc.StartProof(f.ctx, other, c.ID)
	wantCode(t, err, plxerr.ResourceNotFound, "proving another's code")
	wantCode(t, f.svc.Release(f.ctx, other, c.ID), plxerr.ResourceNotFound, "releasing another's code")
	_, err = f.svc.SetRoutes(f.ctx, other, routing.Routes{ShortCodeID: theirs.ID, App: ptr(f.target("production"))})
	wantCode(t, err, plxerr.RouteTargetInvalid, "a route to another's app")
	_, err = f.svc.GetSettings(f.ctx, other, f.target("production"))
	wantCode(t, err, plxerr.ResourceNotFound, "another's settings")
	_, err = f.svc.SetSettings(f.ctx, other, routing.AppSettings{App: f.target("production"), Paused: true})
	wantCode(t, err, plxerr.ResourceNotFound, "pausing another's app")
	if s, err := f.res.Settings(f.ctx, routing.AppRef{Organization: other.OrganizationID, App: f.App, Environment: f.Envs["production"]}); err != nil || s.Paused {
		t.Errorf("settings under another organisation = %+v, %v", s, err)
	}
}

// Verifies: SEC-100, SEC-102.
// Each call needs its permission: a viewer reads and changes nothing.
func TestPermissions_SEC_100(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c := f.active(t, "847")
	if list, err := f.svc.List(f.ctx, f.Viewer, storage.Cursor{}, 10); err != nil || len(list) != 1 {
		t.Errorf("a viewer lists %+v, %v", list, err)
	}
	if _, err := f.svc.GetRoutes(f.ctx, f.Viewer, c.ID); err != nil {
		t.Errorf("a viewer reads the routes: %v", err)
	}
	if _, err := f.svc.GetSettings(f.ctx, f.Viewer, f.target("production")); err != nil {
		t.Errorf("a viewer reads the settings: %v", err)
	}
	for what, call := range map[string]func() error{
		"register": func() error { _, err := f.svc.Register(f.ctx, f.Viewer, "900", "KE", ""); return err },
		"prove":    func() error { _, err := f.svc.StartProof(f.ctx, f.Viewer, c.ID); return err },
		"release":  func() error { return f.svc.Release(f.ctx, f.Viewer, c.ID) },
		"route": func() error {
			_, err := f.svc.SetRoutes(f.ctx, f.Viewer, routing.Routes{ShortCodeID: c.ID, App: ptr(f.target("production"))})
			return err
		},
		"pause": func() error {
			_, err := f.svc.SetSettings(f.ctx, f.Viewer, routing.AppSettings{App: f.target("production"), Paused: true})
			return err
		},
		"list every organisation": func() error {
			_, err := f.svc.ListAwaiting(f.ctx, f.Viewer.Identity, storage.Cursor{}, 10)
			return err
		},
	} {
		wantCode(t, call(), plxerr.PermissionDenied, what)
	}

	noFactor := f.admin
	noFactor.SecondFactor = false
	_, err := f.svc.Decide(f.ctx, noFactor, c.ID, true, "")
	wantCode(t, err, plxerr.MultiFactorRequired, "a decision without a second factor")
}

// Verifies: USSD-012.
// An installation administrator lists the codes that wait for a decision in
// every organisation, a page at a time.
func TestListAwaiting_USSD_012(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	other := f.other(t)
	f.active(t, "100")
	mine := f.register(t, "101")
	theirs, err := f.svc.Register(f.ctx, other, "102", "KE", "")
	if err != nil {
		t.Fatal(err)
	}
	f.register(t, "103")
	for _, id := range []string{mine.ID, theirs.ID} {
		if _, err := f.svc.Confirm(f.ctx, f.admin, id, "contract"); err != nil {
			t.Fatal(err)
		}
	}
	var got []string
	var after storage.Cursor
	for range 3 {
		page, err := f.svc.ListAwaiting(f.ctx, f.admin, after, 1)
		if err != nil {
			t.Fatal(err)
		}
		for _, c := range page {
			got = append(got, c.ID)
			after = storage.Cursor{ID: c.ID}
		}
	}
	if !reflect.DeepEqual(got, []string{mine.ID, theirs.ID}) {
		t.Errorf("waiting = %v, want %s and %s", got, mine.ID, theirs.ID)
	}
}

// Verifies: USSD-012, LIM-001.
// The form of a registration and the number of codes are bounded.
func TestRegister_Refusals_USSD_012(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	for _, tc := range []struct {
		name, code, country, description string
		want                             plxerr.Code
	}{
		{"with its star", "*847", "KE", "", plxerr.InvalidFormat},
		{"one digit", "8", "KE", "", plxerr.InvalidFormat},
		{"nine digits", "847847847", "KE", "", plxerr.InvalidFormat},
		{"a small country", "847", "ke", "", plxerr.InvalidFormat},
		{"no country", "847", "", "", plxerr.InvalidFormat},
		{"a long description", "847", "KE", strings.Repeat("é", 201), plxerr.LimitExceeded},
	} {
		_, err := f.svc.Register(f.ctx, f.Owner, tc.code, tc.country, tc.description)
		wantCode(t, err, tc.want, tc.name)
	}
	f.register(t, "847")
	_, err := f.svc.Register(f.ctx, f.Owner, "848", "KE", "")
	wantCode(t, err, plxerr.LimitExceeded, "one code too many")
}

// Verifies: USSD-012.
// The dial of the one-time number proves the code once; nothing of the number
// is audited, and it is stored as a hash.
func TestDialProof_USSD_012(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c := f.register(t, "847")
	first, err := f.svc.StartProof(f.ctx, f.Owner, c.ID)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.HasPrefix(first.Dial, "*847*") || len(number(first)) != 6 || !first.ExpiresAt.Equal(f.Now.Add(15*time.Minute)) {
		t.Fatal("the challenge does not have its form")
	}
	second, err := f.svc.StartProof(f.ctx, f.Owner, c.ID)
	if err != nil {
		t.Fatal(err)
	}
	if number(first) != number(second) {
		_, err = f.dial("847", number(first))
		wantCode(t, err, plxerr.ShortCodeUnavailable, "a number that was replaced")
	}
	if err := f.Tx(f.ctx, func(ctx context.Context, tx pgx.Tx) error {
		var row string
		if err := tx.QueryRow(ctx, `SELECT short_code_proofs::text FROM short_code_proofs`).Scan(&row); err != nil {
			return err //nolint:wrapcheck // a test
		}
		if strings.Contains(row, ","+number(second)+",") {
			t.Error("the number is stored as it is")
		}
		return nil
	}); err != nil {
		t.Fatal(err)
	}
	_, err = f.res.Resolve(f.ctx, routing.Dial{Adapter: f.NewID(t), Code: "847", SubCode: number(second)})
	wantCode(t, err, plxerr.ShortCodeUnavailable, "the number through another adapter")

	got, err := f.dial("847", number(second))
	if err != nil || got.Kind != routing.KindProof {
		t.Fatalf("the dial of the number = %+v, %v", got, err)
	}
	_, err = f.dial("847", number(second))
	wantCode(t, err, plxerr.ShortCodeUnavailable, "the number a second time")
	list, err := f.svc.List(f.ctx, f.Owner, storage.Cursor{}, 10)
	if err != nil || len(list) != 1 || list[0].State != routing.StateProven || list[0].Proof != routing.ProofDial || !list[0].ProvenAt.Equal(f.Now) {
		t.Fatalf("the proven code = %+v, %v", list, err)
	}
	if rows := f.Audit(t, audit.ShortCodeProven); len(rows) != 1 || rows[0].TargetID != c.ID || strings.Contains(rows[0].Detail, number(second)) {
		t.Errorf("the entry of the dial = %+v", rows)
	}
	if _, err := f.svc.Decide(f.ctx, f.admin, c.ID, true, ""); err != nil {
		t.Fatal(err)
	}
	if rows := f.Audit(t, audit.ShortCodeApproved); len(rows) != 1 || !strings.Contains(rows[0].Detail, "proven by dial") {
		t.Errorf("the approval's entry = %+v", rows)
	}
	for _, row := range f.Audit(t, audit.ShortCodeProofStarted) {
		if strings.Contains(row.Detail, number(first)) || strings.Contains(row.Detail, number(second)) {
			t.Error("an audit entry holds the one-time number")
		}
	}
}

// Verifies: USSD-012.
// Five wrong numbers end a proof, an ordinary dial is not an attempt, and a
// number is refused once its time is over.
func TestDialProof_Refused_USSD_012(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c := f.register(t, "847")
	guess, err := f.svc.StartProof(f.ctx, f.Owner, c.ID)
	if err != nil {
		t.Fatal(err)
	}
	for _, sub := range []string{"", "1", "1*2", "12345a", "1234567"} {
		_, err := f.dial("847", sub)
		wantCode(t, err, plxerr.ShortCodeUnavailable, "an ordinary dial")
	}
	for range 5 {
		_, err := f.dial("847", wrong(guess))
		wantCode(t, err, plxerr.ShortCodeUnavailable, "a wrong number")
	}
	_, err = f.dial("847", number(guess))
	wantCode(t, err, plxerr.ShortCodeUnavailable, "the right number after five wrong ones")

	late, err := f.svc.StartProof(f.ctx, f.Owner, c.ID)
	if err != nil {
		t.Fatal(err)
	}
	f.Now = late.ExpiresAt
	_, err = f.dial("847", number(late))
	wantCode(t, err, plxerr.ShortCodeUnavailable, "a number whose time is over")

	again, err := f.svc.StartProof(f.ctx, f.Owner, c.ID)
	if err != nil {
		t.Fatal(err)
	}
	for range 4 {
		_, err := f.dial("847", wrong(again))
		wantCode(t, err, plxerr.ShortCodeUnavailable, "a wrong number")
	}
	if got, err := f.dial("847", number(again)); err != nil || got.Kind != routing.KindProof {
		t.Errorf("the right number after four wrong ones = %+v, %v", got, err)
	}
}

// Verifies: USSD-013.
// A sub-code opens a plugin or a page the app offers on the channel; anything
// else is refused, naming the sub-code, and the stored routes stay.
func TestSetRoutes_Targets_USSD_013(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c, app := f.active(t, "847"), f.target("production")
	set := f.route(t, routing.Routes{ShortCodeID: c.ID, App: &app, SubCodes: []routing.SubCode{
		{Code: "1", App: app, Plugin: "airtime"}, {Code: "2*5", App: app, Route: "airtime/buy"}, {Code: "3", App: f.target("staging")},
	}})
	if set.Version != 1 || len(set.SubCodes) != 3 || set.SubCodes[2].App.Environment != "staging" {
		t.Fatalf("the routes = %+v", set)
	}
	unknown := routing.AppTarget{App: f.NewID(t), Environment: "production"}
	for _, tc := range []struct {
		name string
		sub  routing.SubCode
	}{
		{"an unknown plugin", routing.SubCode{Code: "7*7", App: app, Plugin: "loans"}},
		{"a plugin that is not on the channel", routing.SubCode{Code: "7*7", App: app, Plugin: "cards"}},
		{"an unknown page", routing.SubCode{Code: "7*7", App: app, Route: "loans"}},
		{"an excluded page", routing.SubCode{Code: "7*7", App: app, Route: "airtime/scan"}},
		{"a plugin and a page", routing.SubCode{Code: "7*7", App: app, Plugin: "airtime", Route: "airtime/buy"}},
		{"an unknown app", routing.SubCode{Code: "7*7", App: unknown}},
		{"an unknown environment", routing.SubCode{Code: "7*7", App: f.target("moon")}},
	} {
		_, err := f.svc.SetRoutes(f.ctx, f.Owner, routing.Routes{ShortCodeID: c.ID, Version: 1, App: &app, SubCodes: []routing.SubCode{tc.sub}})
		wantCode(t, err, plxerr.RouteTargetInvalid, tc.name)
		var e *plxerr.Error
		if !errors.As(err, &e) || e.Details["sub_code"] != "7*7" {
			t.Errorf("%s: the refusal does not name the sub-code: %+v", tc.name, e)
		}
	}
	_, err := f.svc.SetRoutes(f.ctx, f.Owner, routing.Routes{ShortCodeID: c.ID, Version: 1, App: &app, SubCodes: []routing.SubCode{{App: app, Plugin: "airtime"}}})
	wantCode(t, err, plxerr.RouteTargetInvalid, "the code itself opens a plugin")
	if err := f.Tx(f.ctx, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `UPDATE short_code_routes SET plugin_key = 'airtime' WHERE kind = 'root'`)
		return err //nolint:wrapcheck // a test
	}); err == nil {
		t.Error("the database lets the code itself open a plugin")
	}
	_, err = f.svc.SetRoutes(f.ctx, f.Owner, routing.Routes{ShortCodeID: c.ID, App: &app})
	wantCode(t, err, plxerr.RevisionConflict, "routes that changed since")
	got, err := f.svc.GetRoutes(f.ctx, f.Owner, c.ID)
	if err != nil || !reflect.DeepEqual(got, set) {
		t.Errorf("the routes after the refusals = %+v, %v; want %+v", got, err, set)
	}

	for _, tc := range []struct{ sub, plugin, route, env, rest string }{
		{"", "", "", "production", ""},
		{"1*50", "airtime", "", "production", "50"},
		{"2*5", "", "airtime/buy", "production", ""},
		{"2", "", "", "production", "2"},
		{"3", "", "", "staging", ""},
	} {
		got, err := f.dial("847", tc.sub)
		want := routing.Target{Kind: routing.KindApp, App: f.ref(tc.env), Plugin: tc.plugin, Route: tc.route, Rest: tc.rest}
		if err != nil || !reflect.DeepEqual(got, want) {
			t.Errorf("*847*%s# = %+v, %v; want %+v", tc.sub, got, err, want)
		}
	}
}

// Verifies: USSD-013.
// The service reads the plugins and pages from the app's own drafts.
func TestSetRoutes_CurrentDrafts_USSD_013(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	docs, err := document.NewService(document.Options{DB: f.DB, Audit: f.Log, Tenancy: f.Tenancy, IDs: f.Gen, SnapshotDays: 90})
	if err != nil {
		t.Fatal(err)
	}
	svc, err := routing.New(routing.Options{DB: f.DB, Audit: f.Log, IDs: f.Gen, Drafts: docs, Now: f.Clock, Limits: f.Limits})
	if err != nil {
		t.Fatal(err)
	}
	plugin, err := docs.CreateStarterPlugin(f.ctx, f.Owner, f.App, "airtime", "Airtime")
	if err != nil {
		t.Fatal(err)
	}
	c, app := f.active(t, "847"), f.target("production")
	in := routing.Routes{ShortCodeID: c.ID, App: &app, SubCodes: []routing.SubCode{{Code: "1", App: app, Plugin: "airtime"}, {Code: "2", App: app, Route: "airtime"}}}
	_, err = svc.SetRoutes(f.ctx, f.Owner, in)
	wantCode(t, err, plxerr.RouteTargetInvalid, "a plugin that is not on the channel yet")

	const path = "plugins/airtime/plugin.json"
	doc, err := docs.GetDocument(f.ctx, f.Owner, f.App, plugin.ID, path)
	if err != nil {
		t.Fatal(err)
	}
	var manifest map[string]any
	if err := json.Unmarshal(doc.Content, &manifest); err != nil {
		t.Fatal(err)
	}
	manifest["channels"] = map[string]any{"ussd": map[string]any{"enabled": true}}
	data, err := json.Marshal(manifest)
	if err != nil {
		t.Fatal(err)
	}
	if _, _, err := docs.AcquireLock(f.ctx, f.Owner, f.App, plugin.ID, "session", false); err != nil {
		t.Fatal(err)
	}
	if _, err := docs.PutDocument(f.ctx, f.Owner, f.App, plugin.ID, "session", path, data, doc.Revision); err != nil {
		t.Fatal(err)
	}
	if got, err := svc.SetRoutes(f.ctx, f.Owner, in); err != nil || len(got.SubCodes) != 2 {
		t.Errorf("the plugin and its page once they are on the channel = %+v, %v", got, err)
	}
}

// Verifies: USSD-014.
// A shared code shows its apps in order, with their labels and names, without
// the hidden ones; what was dialled after it answers the menu.
func TestMenu_USSD_014(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	second, err := f.Tenancy.CreateApp(f.ctx, f.Owner, "shop", "Shop")
	if err != nil {
		t.Fatal(err)
	}
	c := f.active(t, "847")
	shop := routing.AppTarget{App: second.ID, Environment: "production"}
	in := routing.Routes{ShortCodeID: c.ID, MenuTitle: map[string]string{"en": "Acme", "sw": "Karibu"}, Menu: []routing.MenuEntry{
		{App: shop, Label: map[string]string{"en": "Shopping"}}, {App: f.target("production")}, {App: f.target("staging"), Hidden: true},
	}}
	set := f.route(t, in)
	in.Version = 1
	if !reflect.DeepEqual(set, in) {
		t.Errorf("the stored menu = %+v, want %+v", set, in)
	}
	got, err := f.dial("847", "2")
	if err != nil || got.Kind != routing.KindMenu || got.Rest != "2" || got.MenuTitle["sw"] != "Karibu" || len(got.Menu) != 2 {
		t.Fatalf("the menu = %+v, %v", got, err)
	}
	if first := got.Menu[0]; first.App.App != second.ID || first.Label["en"] != "Shopping" || first.Name != "Shop" {
		t.Errorf("the first entry = %+v", first)
	}
	if next := got.Menu[1]; next.App != f.ref("production") || next.Label != nil || next.Name != "Demo" {
		t.Errorf("the second entry = %+v", next)
	}
	in.Menu[0].Label = map[string]string{"en": strings.Repeat("a", 61)}
	_, err = f.svc.SetRoutes(f.ctx, f.Owner, in)
	wantCode(t, err, plxerr.LimitExceeded, "a label that is too long")
}

// Verifies: USSD-013.
// An app in the trash is not served though its routes are kept, and they go
// when the app does.
func TestAppDeletion_USSD_013(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	second, err := f.Tenancy.CreateApp(f.ctx, f.Owner, "shop", "Shop")
	if err != nil {
		t.Fatal(err)
	}
	c := f.active(t, "847")
	app, shop := f.target("production"), routing.AppTarget{App: second.ID, Environment: "production"}
	f.route(t, routing.Routes{ShortCodeID: c.ID, App: &app, SubCodes: []routing.SubCode{{Code: "1", App: shop}}})
	if got, err := f.dial("847", "1"); err != nil || got.App.App != second.ID {
		t.Fatalf("the sub-code = %+v, %v", got, err)
	}
	item, err := f.Tenancy.DeleteApp(f.ctx, f.Owner, second.ID)
	if err != nil {
		t.Fatal(err)
	}
	f.Now = f.Now.Add(15 * time.Second)
	if got, err := f.dial("847", "1"); err != nil || got.App.App != f.App || got.Rest != "1" {
		t.Errorf("the sub-code of an app in the trash = %+v, %v", got, err)
	}
	if got, err := f.svc.GetRoutes(f.ctx, f.Owner, c.ID); err != nil || len(got.SubCodes) != 1 {
		t.Errorf("the routes with an app in the trash = %+v, %v", got, err)
	}
	_, err = f.svc.SetRoutes(f.ctx, f.Owner, routing.Routes{ShortCodeID: c.ID, Version: 1, App: &shop})
	wantCode(t, err, plxerr.RouteTargetInvalid, "a route to an app in the trash")
	if err := f.Tenancy.PurgeFromTrash(f.ctx, f.Owner, item.ID); err != nil {
		t.Fatal(err)
	}
	if got, err := f.svc.GetRoutes(f.ctx, f.Owner, c.ID); err != nil || len(got.SubCodes) != 0 || got.App == nil {
		t.Errorf("the routes after the app was purged = %+v, %v", got, err)
	}
}

// Verifies: USSD-013, SEC-102, GOV-006.
// Someone who is barred from an app neither routes a code to it nor replaces
// a route that leads to it.
func TestSetRoutes_BarredApp_SEC_102(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	second, err := f.Tenancy.CreateApp(f.ctx, f.Owner, "shop", "Shop")
	if err != nil {
		t.Fatal(err)
	}
	m, _, err := f.Tenancy.AddMember(f.ctx, f.Owner, "", "adm@example.com", "admin")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.Auth.CreateRestriction(f.ctx, f.Owner, auth.RestrictionSpec{SubjectKind: "user", SubjectID: m.UserID, Patterns: []string{"*"}, AppID: second.ID, Reason: "not their app"}); err != nil {
		t.Fatal(err)
	}
	barred, err := f.Auth.Resolve(f.ctx, auth.Identity{Kind: auth.KindUser, ID: m.UserID, UserID: m.UserID, Display: "Adm", SecondFactor: true}.WithStepUp(0), f.Org)
	if err != nil {
		t.Fatal(err)
	}
	c, app := f.active(t, "847"), f.target("production")
	shop := routing.AppTarget{App: second.ID, Environment: "production"}
	_, err = f.svc.SetRoutes(f.ctx, barred, routing.Routes{ShortCodeID: c.ID, App: &shop})
	wantCode(t, err, plxerr.PermissionDenied, "a route to a barred app")
	f.route(t, routing.Routes{ShortCodeID: c.ID, App: &app, SubCodes: []routing.SubCode{{Code: "1", App: shop}}})
	_, err = f.svc.SetRoutes(f.ctx, barred, routing.Routes{ShortCodeID: c.ID, Version: 1, App: &app})
	wantCode(t, err, plxerr.PermissionDenied, "replacing a route to a barred app")
	if got, err := f.svc.GetRoutes(f.ctx, f.Owner, c.ID); err != nil || len(got.SubCodes) != 1 {
		t.Errorf("the routes = %+v, %v", got, err)
	}
}

// Verifies: CHN-024.
// Pausing the channel is versioned, audited and seen by the data plane once
// its cache has expired; it changes one environment only.
func TestSettings_CHN_024(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	app := f.target("production")
	if got, err := f.svc.GetSettings(f.ctx, f.Owner, app); err != nil || got.Version != 0 || got.Paused || got.App != app {
		t.Fatalf("the default settings = %+v, %v", got, err)
	}
	if got, err := f.res.Settings(f.ctx, f.ref("production")); err != nil || got.Paused {
		t.Fatalf("the default settings of the data plane = %+v, %v", got, err)
	}
	set, err := f.svc.SetSettings(f.ctx, f.Owner, routing.AppSettings{App: app, Paused: true, PausedMessage: map[string]string{"en": "Back at noon"}})
	if err != nil || set.Version != 1 || !set.Paused || !set.UpdatedAt.Equal(f.Now) {
		t.Fatalf("the paused settings = %+v, %v", set, err)
	}
	if got, err := f.res.Settings(f.ctx, f.ref("production")); err != nil || got.Paused {
		t.Errorf("the cached settings = %+v, %v", got, err)
	}
	f.Now = f.Now.Add(15 * time.Second)
	if got, err := f.res.Settings(f.ctx, f.ref("production")); err != nil || !got.Paused || got.PausedMessage["en"] != "Back at noon" {
		t.Errorf("the settings after the cache expired = %+v, %v", got, err)
	}
	if got, err := f.res.Settings(f.ctx, f.ref("staging")); err != nil || got.Paused {
		t.Errorf("the settings of another environment = %+v, %v", got, err)
	}

	for _, version := range []int64{0, 7} {
		_, err := f.svc.SetSettings(f.ctx, f.Owner, routing.AppSettings{App: app, Version: version})
		wantCode(t, err, plxerr.RevisionConflict, "settings that changed since")
	}
	_, err = f.svc.SetSettings(f.ctx, f.Owner, routing.AppSettings{App: app, Version: 1, PausedMessage: map[string]string{"en": strings.Repeat("a", 183)}})
	wantCode(t, err, plxerr.LimitExceeded, "a message longer than a screen")
	if set, err = f.svc.SetSettings(f.ctx, f.Owner, routing.AppSettings{App: app, Version: 1}); err != nil || set.Version != 2 || set.Paused {
		t.Errorf("the resumed settings = %+v, %v", set, err)
	}
	rows := f.Audit(t, audit.USSDSettingsSet)
	if len(rows) != 2 || rows[0].TargetID != f.App || !strings.Contains(rows[0].Detail, "paused") || !strings.Contains(rows[1].Detail, "in service") {
		t.Errorf("the settings' entries = %+v", rows)
	}
}

// Verifies: USSD-012, USSD-013.
// The resolver answers an active code from its cache for fifteen seconds, and
// tells a code without a connection from one that is not in service.
func TestResolve_Cache_USSD_013(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c, app, staging := f.active(t, "847"), f.target("production"), f.target("staging")
	_, err := f.dial("847", "")
	wantCode(t, err, plxerr.ShortCodeUnavailable, "an active code without routes")
	f.Now = f.Now.Add(15 * time.Second)
	f.route(t, routing.Routes{ShortCodeID: c.ID, App: &app})
	if got, err := f.dial("847", ""); err != nil || got.App != f.ref("production") {
		t.Fatalf("the first dial = %+v, %v", got, err)
	}
	f.route(t, routing.Routes{ShortCodeID: c.ID, Version: 1, App: &staging})
	f.Now = f.Now.Add(15*time.Second - time.Nanosecond)
	if got, err := f.dial("847", ""); err != nil || got.App != f.ref("production") {
		t.Errorf("a dial within the cache's time = %+v, %v", got, err)
	}
	f.Now = f.Now.Add(time.Nanosecond)
	if got, err := f.dial("847", ""); err != nil || got.App != f.ref("staging") {
		t.Errorf("a dial after it = %+v, %v", got, err)
	}

	f.exec(t, `UPDATE short_codes SET adapter_id = NULL WHERE id = $1`, c.ID)
	f.Now = f.Now.Add(15 * time.Second)
	_, err = f.dial("847", "")
	wantCode(t, err, plxerr.ShortCodeProviderMissing, "a code without a connection")
	_, err = f.dial("999", "")
	wantCode(t, err, plxerr.ShortCodeUnavailable, "an unknown code")
	_, err = f.res.Resolve(f.ctx, routing.Dial{Adapter: "sandbox", Code: "847"})
	wantCode(t, err, plxerr.ShortCodeUnavailable, "an adapter that is not registered")
}

// Verifies: SEC-100, SRV-022.
// The scope of the ussd role reads across organisations and writes nothing
// but the result of a dial that proves a code.
func TestScope_WritesOnlyTheProof_SEC_100(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c := f.active(t, "847")
	fresh := f.register(t, "848")
	app := f.target("production")
	f.route(t, routing.Routes{ShortCodeID: c.ID, App: &app})
	for _, sql := range []string{
		`UPDATE short_codes SET state = 'refused'`,
		`UPDATE short_codes SET state = 'active', proof = 'dial', proven_at = now()`,
		`UPDATE short_codes SET state = 'proven', proof = 'operator', proven_at = now()`,
		`DELETE FROM short_codes`,
		`DELETE FROM short_code_routes`,
		`UPDATE short_code_route_sets SET version = 9`,
		`UPDATE apps SET name = 'taken'`,
	} {
		err := f.DB.InTx(f.ctx, storage.Tenant{Scope: storage.ScopeUSSD}, func(ctx context.Context, tx pgx.Tx) error {
			tag, err := tx.Exec(ctx, sql)
			if err == nil && tag.RowsAffected() > 0 {
				t.Errorf("the scope allows %s", sql)
			}
			return err //nolint:wrapcheck // a test
		})
		if err != nil && !strings.Contains(err.Error(), "row-level security") {
			t.Errorf("%s: %v", sql, err)
		}
	}
	list, err := f.svc.List(f.ctx, f.Owner, storage.Cursor{}, 10)
	if err != nil || len(list) != 2 || list[0].State != routing.StateActive || list[1].ID != fresh.ID || list[1].State != routing.StateUnproven {
		t.Errorf("the codes = %+v, %v", list, err)
	}
}

// ptr returns a pointer to a value.
func ptr[T any](v T) *T { return &v }

// Verifies: USSD-036.
// A change of routes, a code going into service and a released code each
// tell of the environments concerned, old and new.
func TestChangedEnvironments_USSD_036(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c := f.register(t, "847")
	routes := f.route(t, routing.Routes{ShortCodeID: c.ID, App: ptr(f.target("production"))})
	want := func(step string, envs ...string) {
		t.Helper()
		ids := make([]string, 0, len(envs))
		for _, e := range envs {
			ids = append(ids, f.Envs[e])
		}
		slices.Sort(ids)
		slices.Sort(f.changed)
		if !slices.Equal(f.changed, ids) {
			t.Fatalf("%s told of %v, want %v", step, f.changed, ids)
		}
		f.changed = nil
	}
	want("the first routes", "production")
	if _, err := f.svc.Confirm(f.ctx, f.admin, c.ID, "contract 12"); err != nil {
		t.Fatal(err)
	}
	want("a proof")
	if _, err := f.svc.Decide(f.ctx, f.admin, c.ID, true, ""); err != nil {
		t.Fatal(err)
	}
	want("an approval", "production")
	f.route(t, routing.Routes{ShortCodeID: c.ID, Version: routes.Version, App: ptr(f.target("staging"))})
	want("moved routes", "production", "staging")
	if err := f.svc.Release(f.ctx, f.Owner, c.ID); err != nil {
		t.Fatal(err)
	}
	want("a release of the code", "staging")
}
