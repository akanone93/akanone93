// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package releasereq

import (
	"context"
	"fmt"
	"io/fs"
	"slices"
	"strings"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/rollout"
)

// ReleaseBuilds reads publish jobs from the release service.
type ReleaseBuilds struct{ Releases *release.Service }

var _ Builds = ReleaseBuilds{}

// Build implements Builds. The job must belong to the app; a job of another
// organisation is not found (row-level security).
func (b ReleaseBuilds) Build(ctx context.Context, p auth.Principal, appID, jobID string) (Build, error) {
	job, err := b.Releases.GetPublishJob(ctx, p, jobID)
	if err != nil {
		return Build{}, err //nolint:wrapcheck // a domain error
	}
	if job.AppID != appID {
		return Build{}, plxerr.New(plxerr.ResourceNotFound, "no such publish job")
	}
	out := Build{State: job.State}
	for _, d := range job.Diagnostics {
		switch d.Severity {
		case plxerr.SeverityError:
			out.Errors++
		case plxerr.SeverityWarning:
			out.Warnings = append(out.Warnings, fmt.Sprintf("%s@%s", d.Code, d.File))
		}
	}
	if job.State == release.StateSucceeded {
		var v release.Version
		if job.PluginID == "" {
			// The app bundle's job: its versions belong to the app.
			v, err = b.Releases.GetAppVersion(ctx, p, appID, job.Version)
		} else {
			v, err = b.Releases.GetVersion(ctx, p, job.PluginID, job.Version)
		}
		if err != nil {
			return Build{}, err //nolint:wrapcheck // a domain error
		}
		out.PluginKey, out.Version, out.BundleSHA256 = v.PluginKey, v.Version, v.BundleSHA256
	}
	return out, nil
}

// ReleaseMaker makes and promotes app releases with the release service,
// and rolls out the ones with a staged or scheduled plan. Without a rollout
// service such a plan is refused.
type ReleaseMaker struct {
	Releases *release.Service
	Rollouts *rollout.Service
}

var _ Releaser = ReleaseMaker{}

// Create implements Releaser.
func (m ReleaseMaker) Create(ctx context.Context, p auth.Principal, appID, environmentID string, versions map[string]int64, notes string) (int64, error) {
	r, diags, err := m.Releases.CreateRelease(ctx, p, appID, environmentID, versions, notes)
	if err != nil {
		return 0, err //nolint:wrapcheck // a domain error
	}
	if r.ID == "" {
		// Say why, with the findings themselves: the publisher acts on them.
		return 0, plxerr.New(plxerr.ReleaseInconsistent, "the release cannot be made: %s", summarise(diags))
	}
	return r.Sequence, nil
}

// Check implements Releaser.
func (m ReleaseMaker) Check(ctx context.Context, p auth.Principal, appID, environmentID string, versions map[string]int64) error {
	diags, err := m.Releases.CheckRelease(ctx, p, appID, environmentID, versions)
	if err != nil {
		return err //nolint:wrapcheck // a domain error
	}
	if diags.HasErrors() {
		return plxerr.New(plxerr.ReleaseInconsistent, "the release cannot be made in this environment: %s", summarise(diags))
	}
	return nil
}

// CheckPlan implements Releaser.
func (m ReleaseMaker) CheckPlan(ctx context.Context, p auth.Principal, appID, environmentID, channel string, raw []byte) error {
	plan, err := m.plan(raw)
	if err != nil || plan.AtOnce() {
		return err
	}
	return m.Rollouts.Check(ctx, p, plan.Input(appID, environmentID, channel)) //nolint:wrapcheck // a domain error
}

// plan reads a plan and refuses one this installation cannot carry out. A
// request without one releases at once.
func (m ReleaseMaker) plan(raw []byte) (rollout.Plan, error) {
	if len(raw) == 0 {
		return rollout.Plan{}, nil
	}
	plan, err := rollout.ParsePlan(raw)
	if err != nil {
		return rollout.Plan{}, err //nolint:wrapcheck // a domain error
	}
	if m.Rollouts == nil && !plan.AtOnce() {
		return rollout.Plan{}, plxerr.New(plxerr.PreconditionFailed, "this installation cannot carry out a rollout plan")
	}
	return plan, nil
}

// Promote implements Releaser. The request's own approval stands for a
// promotion (release.CoveredBy) but not for a rollout: a rollout asks the
// approval engine itself, as every rollout does (GOV-020, build log row 321).
func (m ReleaseMaker) Promote(ctx context.Context, p auth.Principal, in Promotion) error {
	plan, err := m.plan(in.Plan)
	if err != nil {
		return err
	}
	if plan.AtOnce() {
		_, err := m.Releases.PromoteRelease(ctx, p, in.AppID, in.Sequence, in.EnvironmentID, in.Channel, release.CoveredBy(in.ApprovalRequestID))
		return err //nolint:wrapcheck // a domain error
	}
	started, err := m.rollingOut(ctx, p, in)
	if err != nil || started {
		return err
	}
	create := plan.Input(in.AppID, in.EnvironmentID, in.Channel)
	create.Candidate = in.Sequence
	_, err = m.Rollouts.Create(ctx, p, create)
	return err //nolint:wrapcheck // a domain error
}

// openRollouts is the page size that holds every open rollout of an app: more
// than the most rollouts.activePerApp can be set to.
const openRollouts = 1000

// rollingOut reports whether an earlier call that was cut off already started
// the rollout of the release.
func (m ReleaseMaker) rollingOut(ctx context.Context, p auth.Principal, in Promotion) (bool, error) {
	open, err := m.Rollouts.List(ctx, p, in.AppID, true, "", openRollouts)
	if err != nil {
		return false, err //nolint:wrapcheck // a domain error
	}
	return slices.ContainsFunc(open, func(r rollout.Rollout) bool {
		return r.CandidateSequence == in.Sequence && r.EnvironmentID == in.EnvironmentID && r.Channel == in.Channel
	}), nil
}

// ReleaseSources reads the projects of a visual diff from the release
// service (O-9).
type ReleaseSources struct{ Releases *release.Service }

var _ Sources = ReleaseSources{}

// Projects implements Sources.
func (r ReleaseSources) Projects(ctx context.Context, tx pgx.Tx, appID, environmentID, channel string, built map[string]int64) (before, after fs.FS, err error) {
	return r.Releases.ProjectFiles(ctx, tx, appID, environmentID, channel, built) //nolint:wrapcheck // a domain error
}

// summarise names the first errors of a refused release, at most three, and
// how many more there are.
func summarise(diags plxerr.Diagnostics) string {
	var parts []string
	errs := 0
	for _, d := range diags {
		if d.Severity != plxerr.SeverityError {
			continue
		}
		errs++
		if len(parts) < 3 {
			parts = append(parts, fmt.Sprintf("%s %s", d.Code, d.Message))
		}
	}
	if len(parts) == 0 {
		return fmt.Sprintf("%d diagnostic(s)", len(diags))
	}
	if n := errs - len(parts); n > 0 {
		parts = append(parts, fmt.Sprintf("and %d more", n))
	}
	return strings.Join(parts, "; ")
}
