// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/ai/usage"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
)

// Availability says whether a person can use a task, and why not.
type Availability struct {
	Task prompts.Task
	// Refusal is nil when the task can be used.
	Refusal *plxerr.Error
	// Target would answer.
	Target setup.Target
}

// Available says which tasks a person can use on an app, with their quotas.
// It asks for the permission to read the app only: whoever sees a button
// that does nothing may know why.
func (s *Service) Available(ctx context.Context, p auth.Principal, appID string) ([]Availability, []tenancy.LimitUsage, error) {
	if _, err := parseID(appID, "app"); err != nil {
		return nil, nil, err
	}
	if err := p.AuthorizeApp(auth.AppRead, appID); err != nil {
		return nil, nil, err //nolint:wrapcheck // a domain error
	}
	refusal, err := refusalOf(p, appID)
	if err != nil {
		return nil, nil, err
	}
	out := make([]Availability, 0, len(prompts.Tasks()))
	for _, task := range prompts.Tasks() {
		out = append(out, Availability{Task: task, Refusal: refusal})
	}
	if refusal != nil {
		return out, nil, nil //nolint:nilerr // the refusal is the answer; who may not ask has no quota either
	}
	var levels []tenancy.LimitUsage
	err = s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, tx pgx.Tx, _ *dbgen.Queries) error {
		for i := range out {
			targets, err := s.o.Models.Targets(ctx, tx, p.OrganizationID, out[i].Task)
			if err != nil && !errors.As(err, &out[i].Refusal) {
				return fmt.Errorf("proposal: %w", err)
			}
			if err == nil {
				out[i].Target = targets[0]
			}
		}
		lim, err := s.o.Limits(ctx, tx, p.OrganizationID, appID)
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		levels, err = usage.Levels(ctx, tx, p.OrganizationID, p.UserID, lim, s.o.Now())
		return err //nolint:wrapcheck // names its own failures
	})
	return out, levels, err
}

// refusalOf returns why a person may ask nothing about an app; nil when they
// may, be it only about the app's own documents.
func refusalOf(p auth.Principal, appID string) (*plxerr.Error, error) {
	err := allowed(p, appID, "any")
	if err == nil || allowed(p, appID, "") == nil {
		return nil, nil
	}
	var known *plxerr.Error
	if errors.As(err, &known) {
		return known, nil
	}
	return nil, err
}

// Report is what was used between two days.
type Report struct {
	Rows  []usage.Use
	Total usage.Use
	// Limits are the caller's quotas and the organisation's.
	Limits []tenancy.LimitUsage
}

// Usage reports what was used between two days: by everybody for who holds
// ai.manage, and by the caller for everyone else. A zero to is today, a zero
// from the first day of to's month.
func (s *Service) Usage(ctx context.Context, p auth.Principal, from, to time.Time) (Report, error) {
	if p.OrganizationID == "" || p.UserID == "" {
		return Report{}, plxerr.New(plxerr.PermissionDenied, "only a person has used AI")
	}
	if to.IsZero() {
		to = s.o.Now().UTC()
	}
	if from.IsZero() {
		from = time.Date(to.Year(), to.Month(), 1, 0, 0, 0, 0, time.UTC)
	}
	if to.Before(from) {
		return Report{}, plxerr.New(plxerr.OutOfRange, "the last day is before the first")
	}
	user := p.UserID
	if p.Holds(auth.AIManage) {
		user = ""
	}
	var out Report
	err := s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, tx pgx.Tx, _ *dbgen.Queries) (err error) {
		if out.Rows, out.Total, err = usage.Report(ctx, tx, p.OrganizationID, user, from, to); err != nil {
			return err //nolint:wrapcheck // names its own failures
		}
		lim, err := s.o.Limits(ctx, tx, p.OrganizationID, "")
		if err != nil {
			return err
		}
		out.Limits, err = usage.Levels(ctx, tx, p.OrganizationID, p.UserID, lim, s.o.Now())
		return err //nolint:wrapcheck // names its own failures
	})
	return out, err
}
