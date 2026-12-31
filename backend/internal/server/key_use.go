// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"strings"
	"time"

	"github.com/riverqueue/river"

	"github.com/nightCode42/plux3/backend/internal/config"
	"github.com/nightCode42/plux3/backend/internal/jobs"
)

// KeyUseRecord is the periodic job that signs the record of how often each
// signing key was used (SEC-145).
type KeyUseRecord struct{}

// Kind names the job.
func (KeyUseRecord) Kind() string { return "signing.key_use" }

// InsertOpts puts the job on the maintenance queue.
func (KeyUseRecord) InsertOpts() river.InsertOpts {
	return river.InsertOpts{Queue: jobs.QueueMaintenance}
}

type keyUseWorker struct {
	river.WorkerDefaults[KeyUseRecord]
	svc *Services
}

// Work signs one record.
func (w *keyUseWorker) Work(ctx context.Context, _ *river.Job[KeyUseRecord]) error {
	return w.svc.KeyUse.Publish(ctx, time.Now()) //nolint:wrapcheck // a domain error
}

// KeyUseJobs registers the worker and returns its schedule; a process that
// cannot sign, or an installation that does not publish, has none.
func KeyUseJobs(workers *jobs.Workers, svc *Services) []*river.PeriodicJob {
	if svc.KeyUse == nil || svc.KeyUse.Signer == nil {
		return nil
	}
	jobs.AddWorker(workers, &keyUseWorker{svc: svc})
	return []*river.PeriodicJob{jobs.Every(time.Minute, KeyUseRecord{})}
}

// keyKinds names what a key reference signs: its configured name, or that
// name with an environment's identifier after it.
func keyKinds(k config.SigningKeys) func(keyRef string) string {
	names := []struct{ prefix, kind string }{
		{k.Audit, "audit"},
		{k.Targets, "release"},
		{k.Snapshot, "snapshot"},
		{k.Timestamp, "timestamp"},
		{k.Control, "control"},
		{k.FunctionArtifact, "function"},
	}
	return func(ref string) string {
		for _, n := range names {
			if n.prefix != "" && (ref == n.prefix || strings.HasPrefix(ref, n.prefix+"-")) {
				return n.kind
			}
		}
		return "other"
	}
}
