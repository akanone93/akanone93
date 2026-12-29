// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package usage_test

import (
	"context"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/ai/usage"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// now is the first day of a month, so that yesterday belongs to another one.
var now = time.Date(2026, 11, 1, 9, 30, 0, 0, time.UTC)

// in runs f in a transaction of the world's organisation.
func in(t *testing.T, w *governancetest.World, f func(ctx context.Context, tx pgx.Tx) error) {
	t.Helper()
	if err := w.Tx(context.Background(), f); err != nil {
		t.Fatal(err)
	}
}

// use is one request of a person for a page, with ten tokens for each one
// that was read and one that was written.
func use(user, model string, output int) usage.Use {
	return usage.Use{
		UserID: user, Task: prompts.Page, Provider: "acme", Model: model, Requests: 1, Calls: 2,
		Tokens: provider.Usage{InputTokens: 10 * output, OutputTokens: output, CachedTokens: output},
	}
}

// Verifies: AI-041.
// A person's day and the organisation's month are counted by UTC days, and a
// quota refuses once it is used up, saying when there is room again.
func TestQuotas_AI_041(t *testing.T) {
	t.Parallel()
	w := governancetest.New(t)
	owner, viewer := w.Owner.UserID, w.Viewer.UserID
	in(t, w, func(ctx context.Context, tx pgx.Tx) error {
		for _, u := range []struct {
			at  time.Time
			use usage.Use
		}{
			{now.Add(-10 * time.Hour), use(owner, "large", 1000)}, // yesterday, and another month
			{now, use(owner, "large", 1)},
			{now.Add(time.Hour), use(owner, "large", 2)},
			{now, use(viewer, "large", 10)},
		} {
			if err := usage.Add(ctx, tx, w.Org, u.at, u.use); err != nil {
				return err //nolint:wrapcheck // a test
			}
		}
		return nil
	})
	levels := func(lim limits.Set) (got []int64) {
		in(t, w, func(ctx context.Context, tx pgx.Tx) error {
			all, err := usage.Levels(ctx, tx, w.Org, owner, lim, now)
			for i, want := range []limits.Key{limits.AiRequestsPerHourPerUser, limits.AiTokensPerDayPerUser, limits.AiTokensPerMonthPerOrganization} {
				if err == nil && (all[i].Key != want || all[i].Effective != lim.Get(want) || all[i].HardMax < all[i].Effective) {
					t.Errorf("level %d: %+v", i, all[i])
				}
				got = append(got, all[i].Value)
			}
			return err //nolint:wrapcheck // a test
		})
		return got
	}
	set := limits.Defaults()
	if got := levels(set); got[0] != 0 || got[1] != 33 || got[2] != 143 {
		t.Errorf("requests in the hour, tokens of the day and of the month: %v, want 0, 33 and 143", got)
	}
	for _, c := range []struct {
		key     limits.Key
		value   int64
		refused bool
		says    string
	}{
		{limits.AiTokensPerDayPerUser, 34, false, ""},
		{limits.AiTokensPerDayPerUser, 33, true, "00:00 UTC"},
		{limits.AiTokensPerMonthPerOrganization, 144, false, ""},
		{limits.AiTokensPerMonthPerOrganization, 143, true, "first day of the next"},
	} {
		lim, err := set.Tighten(c.key, limits.ScopeOrganization, c.value)
		if err != nil {
			t.Fatal(err)
		}
		in(t, w, func(ctx context.Context, tx pgx.Tx) error {
			for name, allow := range map[string]func(context.Context, pgx.Tx, string, string, limits.Set, time.Time) error{"a request": usage.Allow, "a call": usage.AllowCall} {
				err := allow(ctx, tx, w.Org, owner, lim, now)
				if code, _ := plxerr.CodeOf(err); (code == plxerr.AIQuotaExceeded) != c.refused || c.refused && !strings.Contains(err.Error(), c.says) {
					t.Errorf("%s with %s = %d: %v", name, c.key, c.value, err)
				}
			}
			return nil
		})
	}
}

// Verifies: AI-041.
// A report joins the days, lists the largest use first and holds only the
// person it was asked for.
func TestReport_AI_041(t *testing.T) {
	t.Parallel()
	w := governancetest.New(t)
	owner, viewer := w.Owner.UserID, w.Viewer.UserID
	in(t, w, func(ctx context.Context, tx pgx.Tx) error {
		for _, u := range []struct {
			at  time.Time
			use usage.Use
		}{
			{now.AddDate(0, 0, -7), use(owner, "large", 500)},
			{now.AddDate(0, 0, -1), use(owner, "large", 3)},
			{now, use(owner, "large", 4)},
			{now, use(owner, "small", 1)},
			{now, use(viewer, "large", 20)},
		} {
			if err := usage.Add(ctx, tx, w.Org, u.at, u.use); err != nil {
				return err //nolint:wrapcheck // a test
			}
		}
		all, total, err := usage.Report(ctx, tx, w.Org, "", now.AddDate(0, 0, -1), now)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		if len(all) != 3 || all[0].UserID != viewer || all[1].Model != "large" || all[1].Requests != 2 || all[1].Tokens.InputTokens != 70 || all[2].Model != "small" {
			t.Errorf("everybody's use: %+v", all)
		}
		if all[1].UserName == "" || all[1].Task != prompts.Page || all[1].Provider != "acme" || all[1].Calls != 4 || all[1].Tokens.CachedTokens != 7 {
			t.Errorf("a row: %+v", all[1])
		}
		if total.Requests != 4 || total.Calls != 8 || total.Tokens.OutputTokens != 28 {
			t.Errorf("the total: %+v", total)
		}
		mine, total, err := usage.Report(ctx, tx, w.Org, viewer, now, now)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		if len(mine) != 1 || mine[0].UserID != viewer || total.Requests != 1 {
			t.Errorf("one person's use: %+v, %+v", mine, total)
		}
		if _, _, err := usage.Report(ctx, tx, w.Org, "nobody", now, now); err == nil {
			t.Error("a person without an identifier was accepted")
		}
		return nil
	})
}
