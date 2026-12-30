// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package storagetest connects integration tests to a real PostgreSQL
// (QA-005).
//
// The database is named by PLUX_TEST_DATABASE_URL — the local server in
// development, a service container in CI. Each test gets its own schema,
// migrated from scratch and dropped afterwards, so tests are independent
// and can run in parallel. Without the variable the tests skip, so
// `go test ./...` stays useful on a machine with no database.
package storagetest

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"fmt"
	"net/url"
	"os"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/storage"
)

// URLVariable is the environment variable naming the test database.
const URLVariable = "PLUX_TEST_DATABASE_URL"

// URL returns the configured database URL, or "" when there is none.
func URL() string { return os.Getenv(URLVariable) }

// Skip skips the test when no database is configured, saying how to
// provide one.
func Skip(t testing.TB) string {
	t.Helper()
	url := URL()
	if url == "" {
		t.Skipf("set %s to run this integration test (QA-005)", URLVariable)
	}
	return url
}

// SchemaURL returns a connection URL whose search path is a fresh,
// empty schema of the test's own, dropped when the test ends. It is for
// tests that start a whole process, which migrates the schema itself.
func SchemaURL(t testing.TB) string {
	t.Helper()
	url := Skip(t)
	schema := "test_" + token()
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	admin, err := pgx.Connect(ctx, url)
	if err != nil {
		t.Fatalf("connect to %s: %v", URLVariable, err)
	}
	defer func() { _ = admin.Close(ctx) }()
	//nolint:misspell // Sanitize is pgx's own spelling
	if _, err := admin.Exec(ctx, "CREATE SCHEMA "+pgx.Identifier{schema}.Sanitize()); err != nil {
		t.Fatalf("create schema: %v", err)
	}
	t.Cleanup(func() { dropSchema(t, url, schema) })
	return withSchema(url, schema)
}

// Open returns a database whose search path is a schema of its own, with
// every migration applied. The schema is dropped when the test ends.
func Open(t testing.TB) *storage.DB {
	t.Helper()
	migrations, err := storage.LoadMigrations(storage.Migrations())
	if err != nil {
		t.Fatalf("load migrations: %v", err)
	}
	return OpenWith(t, migrations)
}

// OpenWith is Open with a migration set of the test's own, for testing
// the migration machinery itself.
func OpenWith(t testing.TB, migrations []storage.Migration) *storage.DB {
	t.Helper()
	url := Skip(t)
	schema := "test_" + token()

	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	admin, err := pgx.Connect(ctx, url)
	if err != nil {
		t.Fatalf("connect to %s: %v", URLVariable, err)
	}
	//nolint:misspell // Sanitize is pgx's own spelling
	if _, err := admin.Exec(ctx, "CREATE SCHEMA "+pgx.Identifier{schema}.Sanitize()); err != nil {
		_ = admin.Close(ctx)
		t.Fatalf("create schema: %v", err)
	}
	if err := admin.Close(ctx); err != nil {
		t.Fatalf("close the admin connection: %v", err)
	}

	db, err := storage.Open(ctx, storage.Options{
		URL:            withSchema(url, schema),
		MaxConnections: 4,
		ConnectTimeout: 10 * time.Second,
	})
	if err != nil {
		t.Fatalf("open: %v", err)
	}
	// Each test migrates its own schema under a lock of that schema, so
	// the tests of every package in parallel migrate side by side instead of
	// one at a time under the server's lock for the whole database (build
	// log row 176). It still gets a budget of its own.
	migrateCtx, cancelMigrate := context.WithTimeout(context.Background(), 3*time.Minute)
	defer cancelMigrate()
	if err := db.MigrateSchema(migrateCtx, migrations); err != nil {
		db.Close()
		t.Fatalf("migrate: %v", err)
	}
	t.Cleanup(func() {
		db.Close()
		dropSchema(t, url, schema)
	})
	return db
}

// dropSchema drops a test's schema one table at a time, each in a
// transaction of its own, and then the schema. A migrated schema holds
// hundreds of tables, and dropping it whole locks every object in one
// transaction: the cleanups of tests that ended together exhausted the
// server's shared lock table ("out of shared memory"). Dropped table by
// table, no transaction holds more than a few locks, and no test waits for
// another.
func dropSchema(t testing.TB, url, schema string) {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Minute)
	defer cancel()
	c, err := pgx.Connect(ctx, url)
	if err != nil {
		t.Logf("drop schema %s: %v", schema, err)
		return
	}
	defer func() { _ = c.Close(ctx) }()
	rows, err := c.Query(ctx, "SELECT tablename FROM pg_tables WHERE schemaname = $1", schema)
	if err != nil {
		t.Logf("drop schema %s: list its tables: %v", schema, err)
		return
	}
	tables, err := pgx.CollectRows(rows, pgx.RowTo[string])
	if err != nil {
		t.Logf("drop schema %s: list its tables: %v", schema, err)
		return
	}
	for _, table := range tables {
		//nolint:misspell // Sanitize is pgx's own spelling
		if _, err := c.Exec(ctx, "DROP TABLE IF EXISTS "+pgx.Identifier{schema, table}.Sanitize()+" CASCADE"); err != nil {
			t.Logf("drop table %s.%s: %v", schema, table, err)
		}
	}
	//nolint:misspell // Sanitize is pgx's own spelling
	if _, err := c.Exec(ctx, "DROP SCHEMA "+pgx.Identifier{schema}.Sanitize()+" CASCADE"); err != nil {
		t.Logf("drop schema %s: %v", schema, err)
	}
}

// withSchema returns the URL with the search path set to one schema, so
// every connection of the pool sees only the test's own tables.
func withSchema(url, schema string) string {
	sep := "?"
	for i := range url {
		if url[i] == '?' {
			sep = "&"
			break
		}
	}
	return url + sep + "search_path=" + schema
}

// token returns a short random identifier for a schema name.
func token() string {
	var b [8]byte
	if _, err := rand.Read(b[:]); err != nil {
		panic(fmt.Sprintf("storagetest: %v", err))
	}
	return hex.EncodeToString(b[:])
}

// AsRole connects to the schema of db as another database role, such as
// plux_ussd (DEP-063), so that a test meets the rights it has in production.
// It skips the test where an administrator has not created the role.
func AsRole(t testing.TB, db *storage.DB, role string) *storage.DB {
	t.Helper()
	ctx := t.Context()
	// It fails where the test user is not an administrator, who has then
	// granted the role or not.
	_, _ = db.Pool().Exec(ctx, `GRANT `+pgx.Identifier{role}.Sanitize()+` TO CURRENT_USER`) //nolint:misspell // pgx's own spelling
	var member bool
	var schema string
	if err := db.Pool().QueryRow(ctx, `SELECT coalesce((SELECT pg_has_role(oid, 'MEMBER') FROM pg_roles WHERE rolname = $1), false), current_schema()`, role).Scan(&member, &schema); err != nil {
		t.Fatal(err)
	}
	if !member {
		t.Skipf("the test user cannot act as %s (DEP-063)", role)
	}
	u, err := url.Parse(URL())
	if err != nil {
		t.Fatal("the test database URL is not a URL")
	}
	q := u.Query()
	q.Set("search_path", schema)
	q.Set("role", role)
	u.RawQuery = q.Encode()
	out, err := storage.Open(ctx, storage.Options{URL: u.String(), MaxConnections: 4})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(out.Close)
	return out
}
