// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package usage counts what requests to AI models consume and holds people
// and organisations to their quotas (AI-041). A day and a month are UTC's.
package usage

import (
	"context"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
)

// Use is what one person consumed for one task with one model.
type Use struct {
	UserID, UserName string
	Task             prompts.Task
	Provider, Model  string
	// Requests counts what people asked, Calls the calls to the provider.
	Requests, Calls int64
	Tokens          provider.Usage
}

// day returns the day of a time.
func day(t time.Time) pgtype.Date {
	return pgtype.Date{Time: t.UTC().Truncate(24 * time.Hour), Valid: true}
}

// Add counts a use on the day of now.
func Add(ctx context.Context, tx pgx.Tx, organizationID string, now time.Time, u Use) error {
	err := dbgen.New(tx).AddAIUsage(ctx, dbgen.AddAIUsageParams{
		OrganizationID: storage.MustUUID(organizationID), Day: day(now), UserID: storage.MustUUID(u.UserID),
		Task: string(u.Task), Provider: u.Provider, Model: u.Model, Requests: u.Requests, Calls: u.Calls,
		InputTokens: int64(u.Tokens.InputTokens), OutputTokens: int64(u.Tokens.OutputTokens), CachedTokens: int64(u.Tokens.CachedTokens),
	})
	if err != nil {
		return fmt.Errorf("usage: %w", err)
	}
	return nil
}

// Levels returns the quotas of a person with what is used of them: requests
// in the last hour, tokens today, and the organisation's tokens this month.
func Levels(ctx context.Context, tx pgx.Tx, organizationID, userID string, lim limits.Set, now time.Time) ([]tenancy.LimitUsage, error) {
	q := dbgen.New(tx)
	org, user := storage.MustUUID(organizationID), storage.MustUUID(userID)
	requests, err := q.CountAIRequestsSince(ctx, dbgen.CountAIRequestsSinceParams{
		OrganizationID: org, UserID: user, CreatedAt: storage.Timestamp(now.Add(-time.Hour)),
	})
	if err != nil {
		return nil, fmt.Errorf("usage: %w", err)
	}
	tokens, err := q.AITokensUsed(ctx, dbgen.AITokensUsedParams{UserID: user, Today: day(now), OrganizationID: org})
	if err != nil {
		return nil, fmt.Errorf("usage: %w", err)
	}
	return []tenancy.LimitUsage{
		level(lim, limits.AiRequestsPerHourPerUser, requests),
		level(lim, limits.AiTokensPerDayPerUser, tokens.OfUser),
		level(lim, limits.AiTokensPerMonthPerOrganization, tokens.OfOrganization),
	}, nil
}

// level describes one quota.
func level(lim limits.Set, key limits.Key, used int64) tenancy.LimitUsage {
	def, _ := limits.Lookup(key)
	return tenancy.LimitUsage{
		Key: key, Unit: def.Unit.String(), Scope: "organization", Value: used, Effective: lim.Get(key), HardMax: def.Max,
		Warning: used >= lim.Warning(key),
	}
}

// Allow refuses a new request when a quota is used up.
func Allow(ctx context.Context, tx pgx.Tx, organizationID, userID string, lim limits.Set, now time.Time) error {
	levels, err := Levels(ctx, tx, organizationID, userID, lim, now)
	if err != nil {
		return err
	}
	return within(levels)
}

// AllowCall refuses another call of a running request when the tokens of the
// person or the organisation are used up.
func AllowCall(ctx context.Context, tx pgx.Tx, organizationID, userID string, lim limits.Set, now time.Time) error {
	levels, err := Levels(ctx, tx, organizationID, userID, lim, now)
	if err != nil {
		return err
	}
	return within(levels[1:])
}

// again says when a quota has room again.
var again = map[limits.Key]string{
	limits.AiRequestsPerHourPerUser:        "you can ask again within the hour",
	limits.AiTokensPerDayPerUser:           "your day starts anew at 00:00 UTC",
	limits.AiTokensPerMonthPerOrganization: "the organisation's month starts anew on the first day of the next one, UTC",
}

// within refuses when a quota is used up.
func within(levels []tenancy.LimitUsage) error {
	for _, l := range levels {
		if l.Value >= l.Effective {
			return plxerr.New(plxerr.AIQuotaExceeded, "the quota %s = %d is used up; %s", l.Key, l.Effective, again[l.Key])
		}
	}
	return nil
}

// reportRows bounds a report: the largest uses first.
const reportRows = 1000

// Report returns what was used between two days, the largest first, and the
// total of it, also of what is not listed; of one person, or for an empty
// userID of everybody.
func Report(ctx context.Context, tx pgx.Tx, organizationID, userID string, from, to time.Time) (list []Use, total Use, err error) {
	org := storage.MustUUID(organizationID)
	user, err := storage.NullUUID(userID)
	if err != nil {
		return nil, Use{}, fmt.Errorf("usage: %w", err)
	}
	q := dbgen.New(tx)
	sum, err := q.TotalAIUsage(ctx, dbgen.TotalAIUsageParams{OrganizationID: org, FromDay: day(from), ToDay: day(to), UserID: user})
	if err != nil {
		return nil, Use{}, fmt.Errorf("usage: %w", err)
	}
	total = Use{
		Requests: sum.Requests, Calls: sum.Calls,
		Tokens: provider.Usage{InputTokens: int(sum.InputTokens), OutputTokens: int(sum.OutputTokens), CachedTokens: int(sum.CachedTokens)},
	}
	rows, err := q.ListAIUsage(ctx, dbgen.ListAIUsageParams{
		OrganizationID: org, FromDay: day(from), ToDay: day(to), UserID: user, PageSize: reportRows,
	})
	if err != nil {
		return nil, Use{}, fmt.Errorf("usage: %w", err)
	}
	out := make([]Use, len(rows))
	for i, r := range rows {
		out[i] = Use{
			UserID: storage.ID(r.UserID), UserName: r.DisplayName, Task: prompts.Task(r.Task), Provider: r.Provider, Model: r.Model,
			Requests: r.Requests, Calls: r.Calls,
			Tokens: provider.Usage{InputTokens: int(r.InputTokens), OutputTokens: int(r.OutputTokens), CachedTokens: int(r.CachedTokens)},
		}
	}
	return out, total, nil
}
