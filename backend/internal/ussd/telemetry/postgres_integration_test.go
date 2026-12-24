// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package telemetry_test

import (
	"context"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/analytics"
	"github.com/nightCode42/plux3/backend/internal/analytics/analyticstest"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textmeter"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"
)

// Verifies: CHN-022, CHN-030, USSD-038.
func TestStoredSessionIsRolledUpMeteredAndFollowed_CHN_022_CHN_030_USSD_038(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	f := analyticstest.New(t, analyticstest.Options{})
	now := f.Clock.Now
	store := telemetry.NewPostgres(f.DB, now)
	usage := textmeter.NewPostgres(f.DB, now)
	meter, err := textmeter.New(usage, f.IDs, now)
	if err != nil {
		t.Fatal(err)
	}
	exporter, err := telemetry.New(telemetry.Options{Events: f.Store, Dev: store, Counter: meter, IDs: f.IDs, Now: now})
	if err != nil {
		t.Fatal(err)
	}
	const number = "+251911234567"
	numbers := &telemetry.Numbers{
		DB: f.DB, IDs: f.IDs, Now: now,
		Hash: func(context.Context, *dbgen.Queries, string, string) (string, error) {
			return "hash-of-the-number", nil
		},
		Limits: func(context.Context, pgx.Tx, string) (limits.Set, error) { return f.Limits, nil },
	}
	owner := f.Owner
	owner.SecondFactor = true
	owner.Identity = owner.WithStepUp(0)
	var env string
	err = f.DB.InTx(ctx, storage.Tenant{OrganizationID: f.Org}, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, "SELECT key FROM environments WHERE id = $1", f.Env).Scan(&env)
	})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := numbers.Allow(ctx, owner, f.App, env, number, "mine", time.Hour); err != nil {
		t.Fatal(err)
	}

	r := exporter.Session(telemetry.Session{Organization: f.Org, App: f.App, Environment: f.Env, ID: "s", UserHash: "hash-of-the-number"})
	r.Emit(ctx, textrt.Event{Name: "session_start"})
	r.Screen("bank", "pay")
	r.Emit(ctx, textrt.Event{Name: "screen_view", Plugin: "bank", Page: "pay"})
	r.Emit(ctx, textrt.Event{Name: "custom", Attributes: map[string]string{"name": number}})
	r.End(time.Minute)
	if err := exporter.Flush(ctx); err != nil {
		t.Fatal(err)
	}
	if err := meter.Flush(ctx); err != nil {
		t.Fatal(err)
	}

	var rows []string
	err = f.DB.InTx(ctx, storage.Tenant{OrganizationID: f.Org}, func(ctx context.Context, tx pgx.Tx) error {
		found, err := tx.Query(ctx, `SELECT row_to_json(e)::text FROM analytics_text_events e
			UNION ALL SELECT encode(event, 'escape') FROM ussd_debug_events
			UNION ALL SELECT row_to_json(n)::text FROM ussd_test_numbers n`)
		if err != nil {
			return err
		}
		rows, err = pgx.CollectRows(found, pgx.RowTo[string])
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	if len(rows) == 0 || slices.ContainsFunc(rows, func(s string) bool { return strings.Contains(s, "911234567") }) {
		t.Errorf("%d rows; a number must not be in any of them", len(rows))
	}

	// The database stamps when it received the events, by its own clock.
	if err := f.Store.Rollup(ctx, f.Org, time.Now().Add(time.Hour)); err != nil {
		t.Fatal(err)
	}
	series, err := f.Store.Query(ctx, f.Org, analytics.Query{
		AppID: f.App, Metric: "screen_view", Channel: "ussd", Granularity: analytics.Day,
		From: now().Add(-48 * time.Hour), To: now().Add(48 * time.Hour), GroupBy: []analytics.Dimension{analytics.ByPage, analytics.ByChannel}, Limit: 10,
	})
	if err != nil {
		t.Fatal(err)
	}
	if len(series.Points) != 1 || series.Points[0].Events != 1 || series.Points[0].Group.Channel != "ussd" || series.Points[0].Group.Page != "pay" {
		t.Errorf("rolled up %+v", series.Points)
	}
	counts, err := usage.Usage(ctx, owner, f.App, now().Add(-48*time.Hour), now(), 10)
	if err != nil {
		t.Fatal(err)
	}
	if len(counts) != 1 || counts[0].Sessions != 1 || counts[0].Screens != 1 || counts[0].Environment != env {
		t.Errorf("metered %+v", counts)
	}
	events, err := numbers.Read(ctx, owner, f.App, env, 0, 10)
	if err != nil {
		t.Fatal(err)
	}
	if len(events) == 0 || events[0].Sequence == 0 {
		t.Errorf("%d dev events", len(events))
	}
}
