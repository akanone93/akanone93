// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"errors"
	"log/slog"
	"time"

	"github.com/riverqueue/river"

	"github.com/nightCode42/plux3/backend/internal/jobs"
)

const (
	// objectAccessEvery is how often the worker looks for versions and
	// releases whose access was not recorded with them.
	objectAccessEvery = 10 * time.Minute
	// objectAccessRound bounds one look, so that the first after an upgrade
	// of a large installation leaves the queue to the other maintenance
	// work: the next one goes on where it stopped.
	objectAccessRound = 5 * time.Minute
)

// RecordObjectAccess is the periodic job that records who may download the
// stored objects of versions and releases made without it (ADR-0117,
// DEP-041): those of an installation upgraded to it, once, and those a
// server of the version before makes during a rolling upgrade.
type RecordObjectAccess struct{}

// Kind names the job.
func (RecordObjectAccess) Kind() string { return "objects.access" }

// InsertOpts puts the job on the maintenance queue, at most one waiting.
func (RecordObjectAccess) InsertOpts() river.InsertOpts {
	return river.InsertOpts{Queue: jobs.QueueMaintenance, UniqueOpts: river.UniqueOpts{ByPeriod: objectAccessEvery}}
}

type objectAccessWorker struct {
	river.WorkerDefaults[RecordObjectAccess]
	svc *Services
	log *slog.Logger
}

// Work records what is missing, one organisation after another, and starts
// the enforcement once none is incomplete. An organisation that fails does
// not hold up the others, but the enforcement waits for it and River tries
// the job again.
func (w *objectAccessWorker) Work(ctx context.Context, _ *river.Job[RecordObjectAccess]) error {
	round, cancel := context.WithTimeout(ctx, objectAccessRound)
	defer cancel()
	var (
		failed             []error
		versions, releases int
	)
	err := w.svc.Tenancy.ForEachOrganization(round, func(org string) error {
		done, err := w.svc.Releases.RecordObjectAccess(round, org)
		versions += done.Versions
		releases += done.Releases
		for _, id := range done.Unreadable {
			w.log.WarnContext(ctx, "the stored bundle of a version cannot be read; its files are not served to the public",
				slog.String("version", id), slog.String("organization", org))
		}
		if round.Err() != nil {
			return round.Err() //nolint:wrapcheck // examined below
		}
		if err != nil {
			failed = append(failed, err)
		}
		return nil
	})
	if versions+releases > 0 {
		w.log.InfoContext(ctx, "object access recorded", slog.Int("versions", versions), slog.Int("releases", releases))
	}
	if round.Err() != nil && ctx.Err() == nil {
		w.log.InfoContext(ctx, "object access goes on in the next round")
		return nil
	}
	if err := errors.Join(append(failed, err)...); err != nil {
		return err
	}
	started, err := w.svc.Releases.EnforceObjectAccess(ctx)
	if started {
		w.log.InfoContext(ctx, "stored objects are now served only to who may have them")
	}
	return err //nolint:wrapcheck // a domain error
}

// ObjectAccessJobs registers the worker and returns its schedule.
func ObjectAccessJobs(workers *jobs.Workers, svc *Services, log *slog.Logger) []*river.PeriodicJob {
	if svc.Releases == nil {
		return nil
	}
	if log == nil {
		log = slog.New(slog.DiscardHandler)
	}
	jobs.AddWorker(workers, &objectAccessWorker{svc: svc, log: log})
	return []*river.PeriodicJob{jobs.Every(objectAccessEvery, RecordObjectAccess{})}
}
