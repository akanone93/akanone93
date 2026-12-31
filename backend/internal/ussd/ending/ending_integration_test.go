// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ending_test

import (
	"context"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/ending"
)

const number = "+251911000001"

func hash(_ context.Context, organization, app, who string) (string, error) {
	return "h" + organization[:4] + app[:4] + who[len(who)-2:], nil
}

// Verifies: USSD-020, USSD-030.
//
// A mark ends what began before it, for one person in one environment. Neither the
// cache nor the audit log holds the number, and only who may end sessions can.
func TestSessionsOfAPersonAreEnded_USSD_020(t *testing.T) {
	t.Parallel()
	ctx := t.Context()
	w := governancetest.New(t)
	now := time.Date(2026, 5, 1, 12, 0, 0, 0, time.UTC)
	shared := cache.NewMemory(func() time.Time { return now })
	marks, err := ending.NewMarks(shared, hash, time.Hour, func() time.Time { return now })
	if err != nil {
		t.Fatal(err)
	}
	s, err := ending.New(w.DB, w.Log, marks)
	if err != nil {
		t.Fatal(err)
	}
	person := func(environment, who string) string {
		name, err := marks.Person(ctx, w.Org, w.App, environment, who)
		if err != nil {
			t.Fatal(err)
		}
		return name
	}
	ended := func(name string, began time.Time) bool {
		t.Helper()
		over, err := marks.Ended(ctx, name, began)
		if err != nil {
			t.Fatal(err)
		}
		return over
	}
	me := person(w.Envs["development"], number)
	if ended(me, now) {
		t.Error("a session is over that nobody ended")
	}
	if err := s.End(ctx, w.Owner, w.App, "development", number); err != nil {
		t.Fatal(err)
	}
	if !ended(me, now) || !ended(me, now.Add(-time.Minute)) || ended(me, now.Add(time.Second)) {
		t.Error("the mark does not divide the sessions before it from those after it")
	}
	if ended(person(w.Envs["development"], "+251911000002"), now) || ended(person("another", number), now) {
		t.Error("the sessions of somebody else, or of another environment, are over")
	}
	var detail string
	if err := w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT detail FROM audit_log WHERE action = $1`, string(audit.USSDSessionsEnded)).Scan(&detail)
	}); err != nil {
		t.Fatal(err)
	}
	if strings.Contains(detail+me, number[1:]) {
		t.Errorf("the number is in the audit log or in the cache: %q %q", detail, me)
	}
	for name, tc := range map[string]struct {
		who              auth.Principal
		app, env, number string
		want             plxerr.Code
	}{
		"not allowed":         {w.Viewer, w.App, "development", number, plxerr.PermissionDenied},
		"no number":           {w.Owner, w.App, "development", "0911", plxerr.InvalidFormat},
		"another environment": {w.Owner, w.App, "nowhere", number, plxerr.ResourceNotFound},
		"what is no app":      {w.Owner, "x", "development", number, plxerr.ResourceNotFound},
	} {
		if code, _ := plxerr.CodeOf(s.End(ctx, tc.who, tc.app, tc.env, tc.number)); code != tc.want {
			t.Errorf("%s: %s, want %s", name, code, tc.want)
		}
	}
}
