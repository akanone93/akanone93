// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussd_test

import (
	"context"
	"errors"
	"net/url"
	"slices"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// rights is everything plux_ussd may do in the database (DEP-063): a table,
// a privilege, and the columns it is limited to. Any other table is closed to
// it. The memberships and restrictions are named by a policy function and
// show no row.
var rights = []string{
	"analytics_text_events INSERT",
	"analytics_text_events SELECT app_id,id,organization_id,time",
	"apps SELECT deleted_at,id,name",
	"audit_log INSERT",
	"audit_log SELECT entry_hash,organization_id,sequence",
	"institution_keys SELECT delegate_id,id,key_id,key_use,not_before,organization_id,public_key,retired_at",
	"memberships SELECT organization_id,team_id,user_id",
	"restriction_policies SELECT app_id,environment,organization_id,patterns,subject_kind,team_id,user_id",
	"short_code_proofs DELETE",
	"short_code_proofs SELECT",
	"short_code_proofs UPDATE attempts",
	"short_code_route_sets SELECT",
	"short_code_routes SELECT",
	"short_code_standby SELECT",
	"short_codes SELECT",
	"short_codes UPDATE proof,proof_reference,proven_at,state",
	"sms_messages INSERT",
	"sms_messages SELECT",
	"sms_messages UPDATE attempts,next_attempt_at,provider_id,reason,sealed,state,updated_at",
	"sms_settings SELECT",
	"text_channel_profiles INSERT",
	"text_channel_profiles SELECT",
	"text_channel_profiles UPDATE consent,locale,updated_at,user_hash",
	"user_data DELETE",
	"user_data INSERT",
	"user_data SELECT",
	"user_data UPDATE expires_at,record,size,updated_at,version",
	"ussd_adapter_status DELETE",
	"ussd_adapter_status INSERT",
	"ussd_adapter_status SELECT",
	"ussd_adapter_status UPDATE",
	"ussd_adapters SELECT",
	"ussd_debug_events DELETE",
	"ussd_debug_events INSERT",
	"ussd_debug_events SELECT at,organization_id,sequence",
	"ussd_delegates SELECT allow_private_addresses,app_id,client_certificate,enabled,endpoint,environment_id,function_name,id,organization_id,purpose,region,server_roots,transport,version",
	"ussd_exceptions SELECT accept_unknown_sim_swap,app_id,channel,environment_id,expires_at,factors,guards,id,organization_id,state",
	"ussd_push_actions INSERT",
	"ussd_push_actions SELECT",
	"ussd_push_actions UPDATE acted_at",
	"ussd_push_settings SELECT",
	"ussd_pushes INSERT",
	"ussd_pushes SELECT",
	"ussd_pushes UPDATE attempts,next_attempt_at,reason,sealed,state,updated_at",
	"ussd_settings SELECT",
	"ussd_test_numbers SELECT app_id,environment_id,expires_at,number_hash,organization_id",
	"ussd_usage INSERT",
	"ussd_usage SELECT",
	"ussd_usage UPDATE",
	"ussd_usage_batches DELETE",
	"ussd_usage_batches INSERT",
	"ussd_usage_batches SELECT",
}

// asRole connects to the world's database as plux_ussd. The role belongs to
// the PostgreSQL server and not to the test, so the test skips where an
// administrator has not created it.
func asRole(t *testing.T, w *governancetest.World) *storage.DB {
	t.Helper()
	ctx := context.Background()
	// The user that created the role in a migration may let itself use it.
	_, _ = w.DB.Pool().Exec(ctx, `GRANT plux_ussd TO CURRENT_USER`)
	var member bool
	err := w.DB.Pool().QueryRow(ctx, `SELECT coalesce((SELECT pg_has_role(oid, 'MEMBER') FROM pg_roles WHERE rolname = 'plux_ussd'), false)`).Scan(&member)
	if err != nil {
		t.Fatal(err)
	}
	if !member {
		t.Skip("the test user cannot act as plux_ussd; as an administrator of the test server run: CREATE ROLE plux_ussd NOLOGIN; GRANT plux_ussd TO plux (DEP-063)")
	}
	var schema string
	if err := w.DB.Pool().QueryRow(ctx, `SELECT current_schema()`).Scan(&schema); err != nil {
		t.Fatal(err)
	}
	u, err := url.Parse(storagetest.URL())
	if err != nil {
		t.Fatal("the test database URL is not a URL")
	}
	q := u.Query()
	q.Set("search_path", schema)
	q.Set("role", "plux_ussd")
	u.RawQuery = q.Encode()
	db, err := storage.Open(ctx, storage.Options{URL: u.String(), MaxConnections: 2})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(db.Close)
	var user string
	if err := db.Pool().QueryRow(ctx, `SELECT current_user`).Scan(&user); err != nil || user != "plux_ussd" {
		t.Fatalf("connected as %q, %v", user, err)
	}
	return db
}

// denied reports whether PostgreSQL refused a statement for want of a right,
// by a grant or by a row-level policy.
func denied(err error) bool {
	var pg *pgconn.PgError
	return errors.As(err, &pg) && pg.Code == "42501"
}

// strs reads a query of one text column.
func strs(t *testing.T, db *storage.DB, sql string) []string {
	t.Helper()
	rows, err := db.Pool().Query(context.Background(), sql)
	if err != nil {
		t.Fatal(err)
	}
	out, err := pgx.CollectRows(rows, pgx.RowTo[string])
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// Verifies: DEP-063.
// The role has exactly the listed rights on the tables of the schema, reads
// no other one, creates nothing, and finds no function that runs with
// another user's rights.
func TestDatabaseRights_DEP_063(t *testing.T) {
	t.Parallel()
	w := governancetest.New(t)
	db := asRole(t, w)
	// An administrator who creates the role later grants its rights with this
	// call; on a role that has them it changes nothing.
	if _, err := w.DB.Pool().Exec(context.Background(), `SELECT plux_ussd_grants()`); err != nil {
		t.Fatal(err)
	}
	got := strs(t, db, `
		WITH tables AS (
		    SELECT c.oid, c.relname FROM pg_class c
		     WHERE c.relnamespace = current_schema()::regnamespace AND c.relkind IN ('r', 'p', 'v', 'm', 'f')
		), on_columns AS (
		    SELECT t.relname, p.name, a.attname::text AS col, has_column_privilege(t.oid, a.attnum, p.name) AS has
		      FROM tables t
		      JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum > 0 AND NOT a.attisdropped
		     CROSS JOIN (VALUES ('SELECT'), ('INSERT'), ('UPDATE'), ('REFERENCES')) p (name)
		), on_tables AS (
		    SELECT t.relname, p.name FROM tables t
		     CROSS JOIN (VALUES ('DELETE'), ('TRUNCATE'), ('TRIGGER')) p (name)
		     WHERE has_table_privilege(t.oid, p.name)
		)
		SELECT relname || ' ' || name || CASE WHEN bool_and(has) THEN '' ELSE ' ' || string_agg(col, ',' ORDER BY col COLLATE "C") FILTER (WHERE has) END AS entry
		  FROM on_columns GROUP BY relname, name HAVING bool_or(has)
		 UNION ALL
		SELECT relname || ' ' || name FROM on_tables`)
	slices.Sort(got)
	if !slices.Equal(got, rights) {
		t.Errorf("the rights of plux_ussd are\n%s\nwant\n%s", strings.Join(got, "\n"), strings.Join(rights, "\n"))
	}

	open := map[string]bool{}
	for _, r := range rights {
		table, _, _ := strings.Cut(r, " ")
		open[table] = true
	}
	tables := strs(t, db, `SELECT relname FROM pg_class WHERE relnamespace = current_schema()::regnamespace AND relkind IN ('r', 'p')`)
	if len(tables) < 50 || !slices.Contains(tables, "users") || !slices.Contains(tables, "installation_secrets") {
		t.Fatalf("the schema has %d tables; the check would prove nothing", len(tables))
	}
	for _, table := range tables {
		if open[table] {
			continue
		}
		if _, err := db.Pool().Exec(context.Background(), `SELECT 1 FROM `+pgx.Identifier{table}.Sanitize()+` LIMIT 1`); !denied(err) { //nolint:misspell // pgx's own spelling
			t.Errorf("reading %s: %v, want a refusal", table, err)
		}
	}
	if _, err := db.Pool().Exec(context.Background(), `CREATE TABLE taken (id int)`); !denied(err) {
		t.Errorf("creating a table: %v, want a refusal", err)
	}
	if f := strs(t, db, `SELECT proname FROM pg_proc WHERE pronamespace = current_schema()::regnamespace AND prosecdef`); len(f) != 0 {
		t.Errorf("functions that run with their owner's rights: %v", f)
	}
}

// drafts is a project with one plugin on the channel.
type drafts struct{}

// DraftFiles returns the project.
func (drafts) DraftFiles(context.Context, pgx.Tx, string) (fstest.MapFS, error) {
	return fstest.MapFS{"plugins/airtime/plugin.json": {Data: []byte(`{"channels":{"ussd":{"enabled":true}}}`)}}, nil
}

// Verifies: DEP-063, USSD-012.
// The resolver works with the role's rights: a dial opens an app, reads its
// settings and proves a code, a wrong number is counted, and the role can
// neither approve the code it proved nor see who works for the organisation,
// whichever organisation its transaction names.
func TestDatabaseRole_ServesDials_DEP_063(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := governancetest.New(t)
	db := asRole(t, w)
	svc, err := routing.New(routing.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Drafts: drafts{}, Now: w.Clock, Limits: w.Limits})
	if err != nil {
		t.Fatal(err)
	}
	resolver, err := routing.NewResolver(db, w.Log, w.Clock)
	if err != nil {
		t.Fatal(err)
	}
	connection := w.NewID(t)
	if err := w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `INSERT INTO ussd_adapters (id, organization_id, name, profile, kind, created_by, updated_by)
			VALUES ($1, $2, 'gateway', 'simulator', 'simulator', 'test', 'test')`, connection, w.Org)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	register := func(code string) routing.ShortCode {
		c, err := svc.Register(ctx, w.Owner, code, "KE", "")
		if err != nil {
			t.Fatal(err)
		}
		if err := w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
			_, err := tx.Exec(ctx, `UPDATE short_codes SET adapter_id = $2 WHERE id = $1`, c.ID, connection)
			return err //nolint:wrapcheck // a test
		}); err != nil {
			t.Fatal(err)
		}
		return c
	}

	active := register("847")
	if _, err := svc.Confirm(ctx, w.Owner.Identity, active.ID, "contract 12"); err != nil {
		t.Fatal(err)
	}
	if _, err := svc.Decide(ctx, w.Owner.Identity, active.ID, true, ""); err != nil {
		t.Fatal(err)
	}
	app := routing.AppTarget{App: w.App, Environment: "production"}
	if _, err := svc.SetRoutes(ctx, w.Owner, routing.Routes{ShortCodeID: active.ID, App: &app}); err != nil {
		t.Fatal(err)
	}
	if _, err := svc.SetSettings(ctx, w.Owner, routing.AppSettings{App: app, Paused: true}); err != nil {
		t.Fatal(err)
	}
	got, err := resolver.Resolve(ctx, routing.Dial{Adapter: connection, Code: "847"})
	if err != nil || got.Kind != routing.KindApp || got.App.App != w.App {
		t.Fatalf("the dial opens %+v, %v", got, err)
	}
	if s, err := resolver.Settings(ctx, got.App); err != nil || !s.Paused {
		t.Errorf("the settings are %+v, %v", s, err)
	}

	waiting := register("848")
	challenge, err := svc.StartProof(ctx, w.Owner, waiting.ID)
	if err != nil {
		t.Fatal(err)
	}
	number := strings.TrimSuffix(challenge.Dial[strings.LastIndex(challenge.Dial, "*")+1:], "#")
	wrong := string('0'+(number[0]-'0'+1)%10) + number[1:]
	if _, err := resolver.Resolve(ctx, routing.Dial{Adapter: connection, Code: "848", SubCode: wrong}); err == nil {
		t.Error("a wrong number proves the code")
	}
	if n := count(t, w.DB, w.Org, `SELECT sum(attempts) FROM short_code_proofs`); n != 1 {
		t.Errorf("%d attempts are counted, want 1", n)
	}
	proof, err := resolver.Resolve(ctx, routing.Dial{Adapter: connection, Code: "848", SubCode: number})
	if err != nil || proof.Kind != routing.KindProof {
		t.Fatalf("the proof opens %+v, %v", proof, err)
	}

	register("849")
	named := storage.Tenant{OrganizationID: w.Org, UserID: w.Owner.UserID, Scope: storage.ScopeUSSD}
	for _, sql := range []string{
		`UPDATE short_codes SET state = 'active' WHERE state = 'proven'`,
		`UPDATE short_codes SET state = 'active', proof = 'dial', proven_at = now() WHERE state = 'unproven'`,
		`UPDATE short_codes SET adapter_id = NULL`,
		`UPDATE short_code_proofs SET expires_at = now() + interval '1 year'`,
		`DELETE FROM short_codes`,
		`UPDATE ussd_settings SET paused = false`,
		`UPDATE apps SET name = 'taken'`,
		`SELECT key FROM apps`,
	} {
		err := db.InTx(ctx, named, func(ctx context.Context, tx pgx.Tx) error {
			tag, err := tx.Exec(ctx, sql)
			if err == nil && tag.RowsAffected() > 0 {
				t.Errorf("the role may run %s", sql)
			}
			return err //nolint:wrapcheck // a test
		})
		if err != nil && !denied(err) {
			t.Errorf("%s: %v", sql, err)
		}
	}
	const members = `SELECT count(user_id) FROM memberships`
	if count(t, w.DB, w.Org, members) == 0 {
		t.Fatal("the organisation has no member; the check would prove nothing")
	}
	if n := count(t, db, w.Org, members); n != 0 {
		t.Errorf("the role sees %d members of the organisation", n)
	}
}

// count reads one number in a transaction of an organisation.
func count(t *testing.T, db *storage.DB, organization, sql string) (n int64) {
	t.Helper()
	if err := db.InTx(context.Background(), storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, sql).Scan(&n) //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	return n
}

// Verifies: DEP-063, SEC-140.
// The role appends to the audit log of the organisation its transaction
// names and to no other, and it cannot change or remove an entry.
func TestDatabaseRole_AppendsToTheAuditLog_DEP_063(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := governancetest.New(t)
	db := asRole(t, w)
	other, err := w.Tenancy.CreateOrganization(ctx, w.Owner.Identity, "globex", "Globex")
	if err != nil {
		t.Fatal(err)
	}
	tenant := storage.Tenant{OrganizationID: w.Org, Scope: storage.ScopeUSSD}
	add := func(organization string) (entry audit.Entry, err error) {
		err = db.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
			entry, err = w.Log.Append(ctx, tx, audit.Entry{
				OrganizationID: organization, Actor: audit.Actor{Kind: "system", ID: "ussd"},
				Action: audit.ShortCodeConfirmed, TargetKind: "short_code", TargetID: w.NewID(t),
			})
			return err //nolint:wrapcheck // a test
		})
		return entry, err
	}
	first, err := add(w.Org)
	if err != nil {
		t.Fatalf("append: %v", err)
	}
	second, err := add(w.Org)
	if err != nil || second.Sequence != first.Sequence+1 || second.PreviousHash != first.EntryHash {
		t.Fatalf("the second entry %d does not extend the first %d: %v", second.Sequence, first.Sequence, err)
	}
	if n := count(t, w.DB, w.Org, `SELECT count(*) FROM audit_log WHERE actor_id = 'ussd'`); n != 2 {
		t.Errorf("the organisation has %d entries of the role, want 2", n)
	}
	for name, organization := range map[string]string{"another organisation": other.ID, "the installation": ""} {
		if _, err := add(organization); !denied(err) {
			t.Errorf("an entry for %s: %v, want a refusal", name, err)
		}
	}
	for _, sql := range []string{`SELECT detail FROM audit_log`, `UPDATE audit_log SET detail = 'changed'`, `DELETE FROM audit_log`, `TRUNCATE audit_log`} {
		if err := db.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
			_, err := tx.Exec(ctx, sql)
			return err //nolint:wrapcheck // a test
		}); !denied(err) {
			t.Errorf("%s: %v, want a refusal", sql, err)
		}
	}
}

// Verifies: DEP-063, USSD-020, USSD-026.
// The registry's reader works with the role's rights. The role can neither
// put an exception in force, nor switch a delegate, nor read why an exception
// was asked for or a delegate's secret.
func TestDatabaseRole_ReadsIdentity_DEP_063(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := governancetest.New(t)
	db := asRole(t, w)
	engine, err := approval.New(approval.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	svc, err := registry.New(registry.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Approvals: engine, Drafts: drafts{}, Now: w.Clock,
		Limits: func(ctx context.Context, tx pgx.Tx, org, _ string) (limits.Set, error) { return w.Limits(ctx, tx, org) },
	})
	if err != nil {
		t.Fatal(err)
	}
	app := registry.AppTarget{App: w.App, Environment: "production"}
	if _, err := svc.PutDelegate(ctx, w.Owner, app, registry.PurposeAuth, registry.DelegateSettings{
		Transport: registry.TransportHTTPS, Endpoint: "https://ussd.bank.example/plux",
	}, 0); err != nil {
		t.Fatal(err)
	}
	if _, err := svc.RequestException(ctx, w.Owner, registry.ExceptionRequest{
		App: app, Channel: registry.ChannelUSSD, Factors: []registry.Factor{registry.FactorPIN}, Reason: "a pilot", ExpiresAt: w.Now.AddDate(0, 1, 0),
	}); err != nil {
		t.Fatal(err)
	}

	reader, err := registry.NewReader(db, w.Clock)
	if err != nil {
		t.Fatal(err)
	}
	env := w.Envs["production"]
	if _, ok, err := reader.AuthDelegate(ctx, w.App, env); ok || err != nil {
		t.Errorf("a delegate that is switched off serves, or: %v", err)
	}
	if list, err := reader.Exceptions(ctx, w.App, env); len(list) != 0 || err != nil {
		t.Errorf("an exception nobody approved is in force, or: %v", err)
	}
	for _, sql := range []string{
		`UPDATE ussd_exceptions SET state = 'active'`, `SELECT reason FROM ussd_exceptions`,
		`UPDATE ussd_delegates SET enabled = true`, `SELECT 1 FROM ussd_delegate_secrets`, `DELETE FROM institution_keys`,
	} {
		for _, tenant := range []storage.Tenant{{Scope: storage.ScopeUSSD}, {OrganizationID: w.Org}} {
			if err := db.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
				_, err := tx.Exec(ctx, sql)
				return err //nolint:wrapcheck // a test
			}); !denied(err) {
				t.Errorf("%s: %v, want a refusal", sql, err)
			}
		}
	}
}
