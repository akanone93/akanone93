// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata_test

import (
	"context"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"net/url"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/keyring"
)

// The people and the records of the tests. The user ID and the values are
// made up to be found again by a search of the database.
const (
	anna  = "customer-anna-4711"
	ben   = "customer-ben-0815"
	notes = "wallet/notes"
)

// world is an organisation with two apps, and the store under test. A test
// moves the clock and tightens the limits before it uses the store.
type world struct {
	*governancetest.World
	second string // another app
	envs   map[string]string
	ring   *ring
	limits limits.Set
	store  *userdata.Hosted
}

func newWorld(t *testing.T) *world {
	t.Helper()
	ctx := context.Background()
	w := &world{World: governancetest.New(t), limits: limits.Defaults(), envs: map[string]string{}}
	app, err := w.Tenancy.CreateApp(ctx, w.Owner, "second", "Second")
	if err != nil {
		t.Fatal(err)
	}
	w.second = app.ID
	w.envs[w.App] = w.Envs["production"]
	if err := w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
		var id string
		err := tx.QueryRow(ctx, `SELECT id::text FROM environments WHERE app_id = $1 AND key = 'production'`, storage.MustUUID(app.ID)).Scan(&id)
		w.envs[app.ID] = id
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	keys, err := runtimes.New(runtimes.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Settings: noSettings{}, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	w.ring = &ring{w: w, keys: keys}
	w.store = w.open(t, w.DB, w.ring)
	return w
}

// noSettings stands for the security settings, which no key depends on here.
type noSettings struct{ runtimes.Settings }

// ring gives a store the data keys as a server runtime has them: those of
// the text-channel keys of the app, whose first one is made when it is asked
// for.
type ring struct {
	w    *world
	keys *runtimes.Service
	mu   sync.Mutex
}

func (r *ring) all(ctx context.Context, organization, app string) (out []userdata.Key, err error) {
	err = r.w.DB.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		out, err = keyring.Keys(ctx, dbgen.New(tx), r.w.Signer, app)
		return err //nolint:wrapcheck // a test
	})
	return out, err //nolint:wrapcheck // a test
}

func (r *ring) UserDataKey(ctx context.Context, organization, app string) ([]byte, string, error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	keys, err := r.all(ctx, organization, app)
	if err == nil && len(keys) == 0 {
		if _, err = r.keys.RotateChannelKey(ctx, r.w.Owner, app); err == nil {
			keys, err = r.all(ctx, organization, app)
		}
	}
	if err != nil {
		return nil, "", err
	}
	newest := keys[len(keys)-1]
	return newest.Secret, newest.ID, nil
}

func (r *ring) OpenUserDataKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	keys, err := r.all(ctx, organization, app)
	if err != nil {
		return nil, err
	}
	for _, k := range keys {
		if k.ID == id {
			return k.Secret, nil
		}
	}
	return nil, errors.New("the app has no such key")
}

// open returns a store of the world on a database and a source of keys.
func (w *world) open(t *testing.T, db *storage.DB, keys userdata.KeySource) *userdata.Hosted {
	t.Helper()
	s, err := userdata.New(userdata.Options{
		DB: db, Keys: keys, Now: w.Clock,
		Limits: func(context.Context, string, string) (limits.Set, error) { return w.limits, nil },
	})
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// of returns the records of a person in the production environment of an app.
func (w *world) of(t *testing.T, h *userdata.Hosted, app, user string) textrt.Store {
	t.Helper()
	return w.in(t, h, app, w.envs[app], user)
}

func (w *world) in(t *testing.T, h *userdata.Hosted, app, environment, user string) textrt.Store {
	t.Helper()
	s, err := h.For(userdata.Scope{Organization: w.Org, App: app, Environment: environment, User: user})
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// tighten lowers a limit.
func (w *world) tighten(t *testing.T, key limits.Key, value int64) {
	t.Helper()
	set, err := w.limits.Tighten(key, limits.ScopeOrganization, value)
	if err != nil {
		t.Fatal(err)
	}
	w.limits = set
}

// rotate gives an app a new data key.
func (w *world) rotate(t *testing.T, app string) {
	t.Helper()
	if _, err := w.ring.keys.RotateChannelKey(context.Background(), w.Owner, app); err != nil {
		t.Fatal(err)
	}
}

// exec runs a statement as the organisation.
func (w *world) exec(t *testing.T, sql string, args ...any) {
	t.Helper()
	if err := w.Tx(context.Background(), func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, sql, args...)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
}

// count reads one number as the organisation.
func (w *world) count(t *testing.T, sql string, args ...any) (n int) {
	t.Helper()
	if err := w.Tx(context.Background(), func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, sql, args...).Scan(&n) //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	return n
}

// put writes a note and returns its version.
func put(t *testing.T, s textrt.Store, key, value string, version int64) int64 {
	t.Helper()
	v, err := s.Put(context.Background(), notes, textrt.Record{Key: key, Value: json.RawMessage(value), Version: version})
	if err != nil {
		t.Fatalf("put: %v", err)
	}
	return v
}

func get(t *testing.T, s textrt.Store, collection, key string) textrt.Record {
	t.Helper()
	r, err := s.Get(context.Background(), collection, key)
	if err != nil {
		t.Fatalf("get: %v", err)
	}
	return r
}

// keys lists the keys of a page of the notes.
func keys(t *testing.T, s textrt.Store, after string, limit int) string {
	t.Helper()
	rs, err := s.List(context.Background(), notes, after, limit)
	if err != nil {
		t.Fatalf("list: %v", err)
	}
	out := make([]string, len(rs))
	for i, r := range rs {
		out[i] = r.Key
	}
	return strings.Join(out, " ")
}

func wantCode(t *testing.T, err error, want plxerr.Code) {
	t.Helper()
	if got, _ := plxerr.CodeOf(err); got != want {
		t.Errorf("the error is %v, want code %d", err, want)
	}
}

// Verifies: CHN-016.
// A record is read as it was written, a collection is listed in the order of
// the keys and by page, and a deleted record is gone.
func TestHosted_RoundTrip_CHN_016(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	s := w.of(t, w.store, w.App, anna)
	if r := get(t, s, notes, "a"); r.Version != 0 || r.Key != "" || r.Value != nil {
		t.Errorf("a record that is not there is %+v", r)
	}
	if err := s.Delete(context.Background(), notes, "a", 7); err != nil {
		t.Errorf("deleting what is not there: %v", err)
	}
	for _, key := range []string{"b", "ä", "a", "c", ""} {
		put(t, s, key, fmt.Sprintf(`{"of":%q,"html":"<b>"}`, key), 0)
	}
	r := get(t, s, notes, "ä")
	if r.Key != "ä" || string(r.Value) != `{"of":"ä","html":"<b>"}` || r.Version == 0 {
		t.Errorf("the record is %+v", r)
	}
	if v := put(t, s, "a", `2`, get(t, s, notes, "a").Version); v == 0 || get(t, s, notes, "a").Version != v {
		t.Error("the version Put returned is not the stored one")
	}
	for _, tc := range []struct {
		after string
		limit int
		want  string
	}{{"", 10, " a b c ä"}, {"", 2, " a"}, {"a", 2, "b c"}, {"c", 10, "ä"}, {"ä", 10, ""}, {"", 0, ""}} {
		if got := keys(t, s, tc.after, tc.limit); got != tc.want {
			t.Errorf("after %q, at most %d: %q, want %q", tc.after, tc.limit, got, tc.want)
		}
	}
	if err := s.Delete(context.Background(), notes, "b", get(t, s, notes, "b").Version); err != nil {
		t.Fatal(err)
	}
	if got := keys(t, s, "", 10); got != " a c ä" {
		t.Errorf("after a delete the keys are %q", got)
	}
	_, err := s.Put(context.Background(), notes, textrt.Record{Key: "x", Value: json.RawMessage(`{`)})
	wantCode(t, err, plxerr.InvalidFormat)
}

// Verifies: CHN-016, CHN-018.
// The records belong to one person, app, environment and collection, and
// follow the person's identity.
func TestHosted_Isolation_CHN_018(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	put(t, w.of(t, w.store, w.App, anna), "k", `"mine"`, 0)
	for name, s := range map[string]textrt.Store{
		"another person":      w.of(t, w.store, w.App, ben),
		"another app":         w.of(t, w.store, w.second, anna),
		"another environment": w.in(t, w.store, w.App, w.Envs["development"], anna),
	} {
		if r := get(t, s, notes, "k"); r.Version != 0 {
			t.Errorf("%s reads the record", name)
		}
		if got := keys(t, s, "", 10); got != "" {
			t.Errorf("%s lists %q", name, got)
		}
		put(t, s, "k", `"other"`, 0)
	}
	same := w.of(t, w.store, w.App, anna)
	if r := get(t, same, "airtime/notes", "k"); r.Version != 0 {
		t.Error("another plugin reads the record")
	}
	if r := get(t, same, notes, "k"); string(r.Value) != `"mine"` {
		t.Errorf("the person's record is %s", r.Value)
	}
	if _, err := w.store.For(userdata.Scope{Organization: w.Org, App: w.App, Environment: w.envs[w.App]}); err == nil {
		t.Error("there is a store for a person who is not identified")
	}
}

// asRole connects to the world's database as plux_ussd; the test skips where
// an administrator has not created the role.
func asRole(t *testing.T, w *world) *storage.DB {
	t.Helper()
	ctx := context.Background()
	_, _ = w.DB.Pool().Exec(ctx, `GRANT plux_ussd TO CURRENT_USER`)
	var member bool
	var schema string
	if err := w.DB.Pool().QueryRow(ctx, `SELECT coalesce((SELECT pg_has_role(oid, 'MEMBER') FROM pg_roles WHERE rolname = 'plux_ussd'), false), current_schema()`).Scan(&member, &schema); err != nil {
		t.Fatal(err)
	}
	if !member {
		t.Skip("the test user cannot act as plux_ussd (DEP-063)")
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
	return db
}

// Verifies: CHN-016.
// The store works with the rights of the ussd role, and that role, whatever
// its transaction names, reaches the rows of one app and environment only.
func TestHosted_DatabaseRole_CHN_016(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	db := asRole(t, w)
	hosted := w.open(t, db, w.ring)
	s := w.of(t, hosted, w.App, anna)
	v := put(t, s, "k", `1`, 0)
	v = put(t, s, "k", `2`, v)
	put(t, s, "gone", `3`, 0)
	if err := s.Delete(ctx, notes, "gone", get(t, s, notes, "gone").Version); err != nil {
		t.Fatal(err)
	}
	if r := get(t, s, notes, "k"); r.Version != v || keys(t, s, "", 5) != "k" {
		t.Errorf("the role reads %+v", r)
	}
	put(t, w.of(t, hosted, w.second, anna), "k", `1`, 0)
	put(t, w.in(t, hosted, w.App, w.Envs["development"], anna), "k", `1`, 0)

	tenant := storage.Tenant{OrganizationID: w.Org, Scope: storage.ScopeUSSD, AppID: w.App, EnvironmentID: w.envs[w.App]}
	other := tenant
	other.AppID = w.second
	unbound := storage.Tenant{OrganizationID: w.Org, Scope: storage.ScopeUSSD}
	for name, tc := range map[string]struct {
		db     *storage.DB
		tenant storage.Tenant
		want   int64
	}{
		"one app and environment":              {db, tenant, 1},
		"the environment of another app":       {db, other, 0},
		"no app":                               {db, unbound, 0},
		"no scope":                             {db, storage.Tenant{OrganizationID: w.Org}, 0},
		"the scope for another user":           {w.DB, unbound, 0},
		"the scope for another user, one app":  {w.DB, tenant, 1},
		"the organisation, as the api role is": {w.DB, storage.Tenant{OrganizationID: w.Org}, 3},
		"no organisation":                      {w.DB, storage.Tenant{}, 0},
	} {
		for _, sql := range []string{`SELECT count(*) FROM user_data`, `WITH gone AS (DELETE FROM user_data RETURNING 1) SELECT count(*) FROM gone`} {
			var n int64
			rollback := errors.New("roll back")
			if err := tc.db.InTx(ctx, tc.tenant, func(ctx context.Context, tx pgx.Tx) error {
				if err := tx.QueryRow(ctx, sql).Scan(&n); err != nil {
					return err //nolint:wrapcheck // a test
				}
				return rollback
			}); !errors.Is(err, rollback) {
				t.Fatalf("%s: %v", name, err)
			}
			if n != tc.want {
				t.Errorf("%s: %s gives %d, want %d", name, sql, n, tc.want)
			}
		}
	}
	for _, sql := range []string{
		`INSERT INTO user_data SELECT organization_id, '` + w.second + `', environment_id, user_hash, collection, key_hash, key_id, record, version, size, updated_at, expires_at FROM user_data`,
		`UPDATE user_data SET user_hash = key_hash`,
		`SELECT count(*) FROM text_channel_keys`,
	} {
		if err := db.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
			_, err := tx.Exec(ctx, sql)
			return err //nolint:wrapcheck // a test
		}); err == nil {
			t.Errorf("the role may run %s", sql)
		}
	}
}

// Verifies: SEC-106, CHN-016.
// No column shows who the person is or what they keep, and a record that was
// moved, or whose version was changed, does not open.
func TestHosted_Sealed_SEC_106(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	s := w.of(t, w.store, w.App, anna)
	put(t, s, "record-key-77", `"value-of-record"`, 0)
	secret, _, err := w.ring.UserDataKey(ctx, w.Org, w.App)
	if err != nil {
		t.Fatal(err)
	}
	var rows []string
	if err := w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
		r, err := tx.Query(ctx, `SELECT d::text FROM user_data d UNION ALL SELECT k::text FROM text_channel_keys k`)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		rows, err = pgx.CollectRows(r, pgx.RowTo[string])
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	text := strings.Join(rows, "\n")
	if len(rows) != 2 || !strings.Contains(text, notes) {
		t.Fatalf("the scan reads %d rows; it would prove nothing", len(rows))
	}
	for name, clear := range map[string]string{"user": anna, "key": "record-key-77", "value": "value-of-record", "data key": string(secret)} {
		if strings.Contains(text, clear) || strings.Contains(text, hex.EncodeToString([]byte(clear))) {
			t.Errorf("the database shows the %s", name)
		}
	}

	put(t, s, "second", `"value-of-second"`, 0)
	opens := func() bool { _, err := s.List(ctx, notes, "", 10); return err == nil }
	if !opens() {
		t.Fatal("the records do not open before they are touched")
	}
	for name, sql := range map[string]string{
		"the version was changed":       `UPDATE user_data SET version = version + 1`,
		"the records were swapped":      `UPDATE user_data d SET record = o.record FROM user_data o WHERE o.key_hash <> d.key_hash`,
		"a byte was changed":            `UPDATE user_data SET record = set_byte(record, 20, 255 - get_byte(record, 20))`,
		"the format is not a known one": `UPDATE user_data SET record = '\x02'`,
		"there is no record":            `UPDATE user_data SET record = ''`,
	} {
		w.exec(t, `CREATE TABLE IF NOT EXISTS kept AS SELECT * FROM user_data`)
		w.exec(t, sql)
		if opens() {
			t.Errorf("a record opens although %s", name)
		}
		w.exec(t, `UPDATE user_data d SET record = k.record, version = k.version FROM kept k WHERE k.key_hash = d.key_hash`)
		if !opens() {
			t.Fatal("the records do not open after they were put back")
		}
	}
}

// Verifies: CHN-031.
// A write that names another version than the stored one is refused, also
// when the record was deleted and made again, and of many writers who read
// the same version one wins.
func TestHosted_Conflicts_CHN_031(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	s := w.of(t, w.store, w.App, anna)
	first := put(t, s, "k", `1`, 0)
	second := put(t, s, "k", `2`, first)
	for name, version := range map[string]int64{"a new record": 0, "an old version": first, "a version that never was": second + 1} {
		_, err := s.Put(ctx, notes, textrt.Record{Key: "k", Value: json.RawMessage(`3`), Version: version})
		if got, _ := plxerr.CodeOf(err); got != plxerr.UserDataConflict {
			t.Errorf("%s: %v", name, err)
		}
		wantCode(t, s.Delete(ctx, notes, "k", version), plxerr.UserDataConflict)
	}
	if err := s.Delete(ctx, notes, "k", second); err != nil {
		t.Fatal(err)
	}
	_, err := s.Put(ctx, notes, textrt.Record{Key: "k", Value: json.RawMessage(`3`), Version: second})
	wantCode(t, err, plxerr.UserDataConflict)
	w.Now = w.Now.Add(time.Second)
	again := put(t, s, "k", `3`, 0)
	if again == first || again == second {
		t.Error("a record that was made again has a version somebody may have read")
	}

	won, codes := race(func(i int) error {
		_, err := w.of(t, w.store, w.App, anna).Put(ctx, notes, textrt.Record{Key: "k", Value: json.RawMessage(fmt.Sprint(i)), Version: again})
		return err //nolint:wrapcheck // a test
	})
	if won != 1 || codes[plxerr.UserDataConflict] != writers-1 {
		t.Errorf("%d writers won, the others got %v", won, codes)
	}
	won, codes = race(func(int) error {
		_, err := w.of(t, w.store, w.App, anna).Put(ctx, notes, textrt.Record{Key: "new", Value: json.RawMessage(`0`)})
		return err //nolint:wrapcheck // a test
	})
	if won != 1 || codes[plxerr.UserDataConflict] != writers-1 {
		t.Errorf("%d writers made the record, the others got %v", won, codes)
	}
}

// writers is how many write at the same time.
const writers = 20

// race runs f for every writer at once and counts who succeeded and which
// codes the others got.
func race(f func(i int) error) (won int, codes map[plxerr.Code]int) {
	codes = map[plxerr.Code]int{}
	var mu sync.Mutex
	var wg sync.WaitGroup
	for i := range writers {
		wg.Go(func() {
			err := f(i)
			mu.Lock()
			defer mu.Unlock()
			if err == nil {
				won++
				return
			}
			code, _ := plxerr.CodeOf(err)
			codes[code]++
		})
	}
	wg.Wait()
	return won, codes
}

// Verifies: CHN-016.
// The quotas hold for one writer and for many at once, a smaller record
// always passes, and expired records do not count.
func TestHosted_Quotas_CHN_016(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	w.tighten(t, limits.UserDataRecordBytes, 100)
	w.tighten(t, limits.UserDataBytesPerUser, 300)
	w.tighten(t, limits.UserDataRecordsPerCollection, 7)
	try := func(user, collection, key string, size int, version int64) error {
		value := `"` + strings.Repeat("x", size-len(key)-2) + `"`
		_, err := w.of(t, w.store, w.App, user).Put(ctx, collection, textrt.Record{Key: key, Value: json.RawMessage(value), Version: version})
		return err //nolint:wrapcheck // a test
	}
	if err := try(anna, notes, "k", 100, 0); err != nil {
		t.Errorf("a record of the largest size: %v", err)
	}
	wantCode(t, try(anna, notes, "l", 101, 0), plxerr.UserDataQuotaExceeded)

	won, codes := race(func(i int) error { return try(ben, notes, fmt.Sprintf("%02d", i), 10, 0) })
	if won != 7 || codes[plxerr.UserDataQuotaExceeded] != writers-7 {
		t.Errorf("%d of %d records fit into a collection of 7, the others got %v", won, writers, codes)
	}
	won, codes = race(func(i int) error { return try(anna, fmt.Sprintf("wallet/%02d", i), "k", 50, 0) })
	if won != 4 || codes[plxerr.UserDataQuotaExceeded] != writers-4 {
		t.Errorf("%d records of 50 bytes fit into 200, the others got %v", won, codes)
	}
	if n := w.count(t, `SELECT sum(size) FROM (SELECT sum(size) AS size FROM user_data GROUP BY user_hash) s WHERE size > 70`); n != 300 {
		t.Errorf("the person holds %d bytes, want 300", n)
	}

	w.tighten(t, limits.UserDataBytesPerUser, 150)
	v := get(t, w.of(t, w.store, w.App, anna), notes, "k").Version
	if err := try(anna, notes, "k", 90, v); err != nil {
		t.Errorf("a smaller record over the quota: %v", err)
	}
	wantCode(t, try(anna, notes, "k", 95, v+1), plxerr.UserDataQuotaExceeded)

	w.Now = w.Now.AddDate(2, 0, 0)
	if err := try(anna, notes, "k", 100, 0); err != nil {
		t.Errorf("after the retention: %v", err)
	}
}

// Verifies: SEC-106, CHN-031.
// After a rotation the store reads what the old key sealed and lists both,
// a write moves a record to the new key, and a process that still seals with
// the old key neither misses a record nor makes it twice.
func TestHosted_Rotation_SEC_106(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	stale := &lateKeys{KeySource: w.ring}
	s, late := w.of(t, w.store, w.App, anna), w.of(t, w.open(t, w.DB, stale), w.App, anna)
	for _, key := range []string{"a", "b", "c"} {
		put(t, s, key, `"old"`, 0)
	}
	put(t, late, "d", `"old"`, 0)
	underOld := `SELECT count(*) FROM user_data WHERE key_id = (SELECT id FROM text_channel_keys WHERE app_id = '` + w.App + `' ORDER BY created_at LIMIT 1)`
	w.rotate(t, w.App)
	if n := w.count(t, underOld); n != 4 {
		t.Fatalf("%d records are under the old key, want 4", n)
	}

	put(t, s, "b", `"new"`, get(t, s, notes, "b").Version)
	if n := w.count(t, underOld); n != 3 {
		t.Errorf("%d records are under the old key after a write, want 3", n)
	}
	for name, r := range map[string]textrt.Store{"the store": s, "a new session": w.of(t, w.store, w.App, anna), "a process with the old key": late} {
		if got := keys(t, r, "", 10); got != "a b c d" {
			t.Errorf("%s lists %q", name, got)
		}
		if got := get(t, r, notes, "b"); string(got.Value) != `"new"` {
			t.Errorf("%s reads %s", name, got.Value)
		}
	}
	_, err := late.Put(ctx, notes, textrt.Record{Key: "b", Value: json.RawMessage(`0`)})
	wantCode(t, err, plxerr.UserDataConflict)
	put(t, late, "b", `"late"`, get(t, late, notes, "b").Version)
	if got := get(t, s, notes, "b"); string(got.Value) != `"late"` || w.count(t, `SELECT count(*) FROM user_data`) != 4 {
		t.Errorf("after a write under the old key the record is %s", got.Value)
	}
	if err := s.Delete(ctx, notes, "c", get(t, s, notes, "c").Version); err != nil || keys(t, late, "", 10) != "a b d" {
		t.Errorf("deleting what the old key sealed: %v", err)
	}
	w.tighten(t, limits.UserDataRecordsPerCollection, 3)
	_, err = s.Put(ctx, notes, textrt.Record{Key: "e", Value: json.RawMessage(`0`)})
	wantCode(t, err, plxerr.UserDataQuotaExceeded)

	stale.fail = true
	fresh := w.of(t, w.open(t, w.DB, stale), w.App, anna)
	if _, err := fresh.Get(ctx, notes, "a"); err == nil {
		t.Error("a record is not there although its key could not be opened")
	}
}

// lateKeys has not heard of a rotation yet: the first key it gave stays its
// current one.
type lateKeys struct {
	userdata.KeySource
	key  []byte
	id   string
	fail bool
}

func (l *lateKeys) UserDataKey(ctx context.Context, organization, app string) ([]byte, string, error) {
	if l.fail || l.key == nil {
		key, id, err := l.KeySource.UserDataKey(ctx, organization, app)
		if l.fail || err != nil {
			return key, id, err //nolint:wrapcheck // a test
		}
		l.key, l.id = key, id
	}
	return l.key, l.id, nil
}

func (l *lateKeys) OpenUserDataKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	if l.fail {
		return nil, errors.New("the key backend does not answer")
	}
	return l.KeySource.OpenUserDataKey(ctx, organization, app, id) //nolint:wrapcheck // a test
}

// Verifies: CHN-016.
// Records are kept while the person uses the app and gone once they stay
// away for the retention, before and after the sweep.
func TestHosted_Retention_CHN_016(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	w.tighten(t, limits.UserDataRetentionDays, 30)
	s, away := w.of(t, w.store, w.App, anna), w.of(t, w.store, w.App, ben)
	put(t, s, "old", `1`, 0)
	put(t, away, "old", `1`, 0)
	w.Now = w.Now.AddDate(0, 0, 20)
	put(t, s, "young", `1`, 0)
	w.Now = w.Now.AddDate(0, 0, 10)
	if got := keys(t, s, "", 10); got != "old young" {
		t.Errorf("a person who uses the app keeps %q", got)
	}
	if r := get(t, away, notes, "old"); r.Version != 0 || keys(t, away, "", 10) != "" {
		t.Error("a person who stayed away keeps a record")
	}
	put(t, away, "old", `2`, 0)
	put(t, w.of(t, w.store, w.second, ben), "x", `1`, 0)

	w.Now = w.Now.AddDate(0, 0, 21)
	n, err := userdata.Sweep(ctx, w.DB, w.Org, w.Now)
	if err != nil || n != 2 {
		t.Errorf("the sweep removes %d records, want 2: %v", n, err)
	}
	if left := w.count(t, `SELECT count(*) FROM user_data`); left != 2 {
		t.Errorf("%d records are left, want 2", left)
	}
	if _, err := userdata.Sweep(ctx, w.DB, "no-organisation", w.Now); err == nil {
		t.Error("the sweep runs for an organisation that is none")
	}

	// More than one batch.
	w.exec(t, `INSERT INTO user_data SELECT organization_id, app_id, environment_id, user_hash, 'many', decode(lpad(to_hex(i), 64, '0'), 'hex'), key_id, record, version, size, updated_at, updated_at
		FROM (SELECT * FROM user_data LIMIT 1) d, generate_series(1, 1500) i`)
	if n, err := userdata.Sweep(ctx, w.DB, w.Org, w.Now); err != nil || n != 1500 {
		t.Errorf("the sweep removes %d records, want 1500: %v", n, err)
	}
}

// Verifies: CHN-016.
// The records go with their environment and with their app.
func TestHosted_DeletedApp_CHN_016(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	put(t, w.of(t, w.store, w.App, anna), "k", `1`, 0)
	put(t, w.in(t, w.store, w.App, w.Envs["development"], anna), "k", `1`, 0)
	put(t, w.of(t, w.store, w.second, anna), "k", `1`, 0)
	w.exec(t, `DELETE FROM environments WHERE id = $1`, storage.MustUUID(w.Envs["development"]))
	if n := w.count(t, `SELECT count(*) FROM user_data`); n != 2 {
		t.Errorf("%d records are left without the environment, want 2", n)
	}
	w.exec(t, `DELETE FROM apps WHERE id = $1`, storage.MustUUID(w.App))
	if n := w.count(t, `SELECT (SELECT count(*) FROM user_data) * 10 + (SELECT count(*) FROM text_channel_keys)`); n != 11 {
		t.Errorf("the records and keys that are left are %d, want one of each", n)
	}
}

// Verifies: SEC-162, CHN-016.
// Everything held about a person is exported and erased, under every key and
// in every environment, and nothing of anybody else. An app with records
// that no known key opens gets an error and not an answer that hides them.
func TestSubjects_ExportAndErase_SEC_162(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	people := userdata.NewSubjects(func(ctx context.Context, q *dbgen.Queries, _, app string) ([]userdata.Key, error) {
		return keyring.Keys(ctx, q, w.Signer, app)
	})
	run := func(f func(context.Context, *dbgen.Queries) error) error {
		return w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error { return f(ctx, dbgen.New(tx)) })
	}
	name := func(app, user string) (out []byte) {
		if err := run(func(ctx context.Context, q *dbgen.Queries) (err error) {
			out, err = people.Pseudonym(ctx, q, w.Org, app, user)
			return err //nolint:wrapcheck // a test
		}); err != nil {
			t.Fatal(err)
		}
		return out
	}
	if name(w.App, anna) != nil {
		t.Error("a person of an app that never had a key has a pseudonym")
	}
	put(t, w.of(t, w.store, w.App, anna), "a", `{"n":1}`, 0)
	put(t, w.of(t, w.store, w.App, ben), "a", `1`, 0)
	put(t, w.of(t, w.store, w.second, anna), "a", `1`, 0)
	before := name(w.App, anna)
	w.rotate(t, w.App)
	put(t, w.in(t, w.store, w.App, w.Envs["development"], anna), "b", `2`, 0)
	if after := name(w.App, anna); len(after) != 32 || string(after) != string(before) {
		t.Error("the pseudonym changed with the key")
	}
	if n := w.count(t, `SELECT count(*) FROM user_data WHERE user_hash = $1`, before); n != 0 || string(name(w.second, anna)) == string(before) || string(name(w.App, ben)) == string(before) {
		t.Error("the pseudonym leads to the rows, or is somebody else's too")
	}

	var docs [][]byte
	export := func(ctx context.Context, q *dbgen.Queries) (err error) {
		docs, err = people.Export(ctx, q, w.Org, w.App, anna, 10)
		return err //nolint:wrapcheck // a test
	}
	if err := run(export); err != nil {
		t.Fatal(err)
	}
	found := map[string]string{}
	for _, doc := range docs {
		var r struct {
			EnvironmentID, Collection, Key string
			Value                          json.RawMessage
			Version                        int64
		}
		if err := json.Unmarshal(doc, &r); err != nil {
			t.Fatal(err)
		}
		if r.Collection != notes || r.Version == 0 {
			t.Errorf("a document lacks its collection or version")
		}
		found[r.EnvironmentID+r.Key] = string(r.Value)
	}
	if len(found) != 2 || found[w.envs[w.App]+"a"] != `{"n":1}` || found[w.Envs["development"]+"b"] != `2` {
		t.Errorf("the export has %d documents, want both records of the person", len(docs))
	}

	erase := func(ctx context.Context, q *dbgen.Queries) error {
		n, err := people.Erase(ctx, q, w.Org, w.App, anna)
		if err == nil && n != 2 {
			t.Errorf("the erasure removes %d records, want 2", n)
		}
		return err //nolint:wrapcheck // a test
	}
	if err := run(erase); err != nil {
		t.Fatal(err)
	}
	if keys(t, w.of(t, w.store, w.App, anna), "", 10) != "" || keys(t, w.of(t, w.store, w.App, ben), "", 10) != "a" || keys(t, w.of(t, w.store, w.second, anna), "", 10) != "a" {
		t.Error("the erasure left a record of the person or took one of somebody else")
	}

	w.exec(t, `DELETE FROM text_channel_keys WHERE app_id = $1`, storage.MustUUID(w.App))
	if run(export) == nil || run(erase) == nil {
		t.Error("an app with records that no key opens gets an answer")
	}
}

// Verifies: SEC-106.
// The data keys come from the text-channel keys of the app: a rotation gives
// a new one and keeps the old, no other organisation or app opens it, and a
// store needs all its parts.
func TestKeyring_SEC_106(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	first, id, err := w.ring.UserDataKey(ctx, w.Org, w.App)
	if err != nil || len(first) != 32 {
		t.Fatalf("the key has %d bytes: %v", len(first), err)
	}
	w.rotate(t, w.App)
	second, next, err := w.ring.UserDataKey(ctx, w.Org, w.App)
	if err != nil || next == id || string(second) == string(first) {
		t.Errorf("the rotation gives no new key: %v", err)
	}
	if old, err := w.ring.OpenUserDataKey(ctx, w.Org, w.App, id); err != nil || string(old) != string(first) {
		t.Errorf("the retired key does not open: %v", err)
	}
	other, err := w.Tenancy.CreateOrganization(ctx, w.Owner.Identity, "globex", "Globex")
	if err != nil {
		t.Fatal(err)
	}
	for name, open := range map[string]func() error{
		"another app":            func() error { _, err := w.ring.OpenUserDataKey(ctx, w.Org, w.second, id); return err },
		"another organisation":   func() error { _, err := w.ring.OpenUserDataKey(ctx, other.ID, w.App, id); return err },
		"an ID that is none":     func() error { _, err := w.ring.OpenUserDataKey(ctx, w.Org, w.App, "k1"); return err },
		"an app that is none":    func() error { _, _, err := w.ring.UserDataKey(ctx, w.Org, "app"); return err },
		"no organisation at all": func() error { _, _, err := w.ring.UserDataKey(ctx, "org", w.App); return err },
	} {
		if open() == nil {
			t.Errorf("%s opens the key", name)
		}
	}
	w.exec(t, `UPDATE text_channel_keys SET app_id = $1 WHERE id = $2`, storage.MustUUID(w.second), storage.MustUUID(id))
	if _, err := w.ring.OpenUserDataKey(ctx, w.Org, w.second, id); err == nil {
		t.Error("a sealed key opens after it was moved to another app")
	}
	if _, err := userdata.New(userdata.Options{DB: w.DB}); err == nil {
		t.Error("a store without keys is made")
	}
}
