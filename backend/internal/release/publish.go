// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/icons/fonts"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/compiler/media"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
)

// Publish job states.
const (
	StateQueued    = "queued"
	StateRunning   = "running"
	StateSucceeded = "succeeded"
	StateFailed    = "failed"
	StateCancelled = "cancelled"
)

// Stages a publish reports, in order, with the progress each starts at.
var stages = []struct {
	name    string
	percent int32
}{
	{"sources", 5}, {"assets", 10}, {"compile", 20}, {"check", 60}, {"sign", 70}, {"store", 80}, {"record", 95},
}

// PublishJob is a publish and its progress (SRV-050).
type PublishJob struct {
	ID            string
	AppID         string
	PluginID      string
	EnvironmentID string
	Revision      int64
	SnapshotID    string
	State         string
	Stage         string
	Percent       int32
	Version       int64
	Diagnostics   plxerr.Diagnostics
	Actor         audit.Actor
	CreatedAt     time.Time
	FinishedAt    time.Time
}

// Done reports whether the job has finished, one way or another.
func (j PublishJob) Done() bool {
	return j.State == StateSucceeded || j.State == StateFailed || j.State == StateCancelled
}

// PublishRequest is what a publish is asked to do.
type PublishRequest struct {
	AppID, PluginID, EnvironmentID string
	// Revision freezes a draft revision; zero is the current one.
	Revision            int64
	Label, Notes        string
	AcknowledgeWarnings bool
	// Companions are the other parts built with this one for the same
	// release request: plugin IDs, an empty one naming the app-level draft.
	// They are compiled at their current drafts, frozen with this one, not
	// at their newest versions (REL-003).
	Companions []string
}

// companion is another part of a release request frozen with a publish: its
// plugin ID, empty for the app-level draft, and the snapshot it is compiled
// at.
type companion struct {
	PluginID   string `json:"plugin_id"`
	SnapshotID string `json:"snapshot_id"`
}

// Publish freezes a draft and starts a durable publish job (SRV-050).
// An empty plugin ID publishes the app bundle. Idempotency of repeated
// calls is the API edge's (SRV-005).
func (s *Service) Publish(ctx context.Context, p auth.Principal, r PublishRequest) (PublishJob, error) {
	if err := authorizeSomeEnvironment(p, auth.ReleasePublish, r.AppID); err != nil {
		return PublishJob{}, err
	}
	if s.o.Jobs == nil {
		return PublishJob{}, errors.New("release: no job queue to publish with")
	}
	if len(r.Label) > 64 || len(r.Notes) > 10000 {
		return PublishJob{}, plxerr.New(plxerr.OutOfRange, "a label is at most 64 characters and notes at most 10,000")
	}
	var out PublishJob
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		out, err = s.enqueuePublish(ctx, tx, p, r)
		return err
	})
	return out, err
}

// enqueuePublish freezes the draft, checks the security-profile floor of the
// environment, records the publish job and queues it, in the caller's
// transaction.
func (s *Service) enqueuePublish(ctx context.Context, tx pgx.Tx, p auth.Principal, r PublishRequest) (PublishJob, error) {
	q := dbgen.New(tx)
	app, env, err := s.environment(ctx, q, r.AppID, r.EnvironmentID)
	if err != nil {
		return PublishJob{}, err
	}
	if err := authorizeEnvironment(p, auth.ReleasePublish, r.AppID, env.Key); err != nil {
		return PublishJob{}, err
	}
	frozen, companions, err := s.freezeParts(ctx, tx, r)
	if err != nil {
		return PublishJob{}, err
	}
	companionsJSON, err := json.Marshal(companions)
	if err != nil {
		return PublishJob{}, fmt.Errorf("release: encode the companions: %w", err)
	}
	snapshot := ""
	if r.PluginID == "" {
		snapshot = frozen.SnapshotID
	}
	profile, err := s.o.Documents.AppProfile(ctx, tx, r.AppID, snapshot)
	if err != nil {
		return PublishJob{}, err //nolint:wrapcheck // a domain error
	}
	if err := s.requireProfileFloor(ctx, r.AppID, storage.ID(env.ID), string(profile)); err != nil {
		return PublishJob{}, err
	}
	id, err := s.newID()
	if err != nil {
		return PublishJob{}, err
	}
	var plugin pgtype.UUID
	if r.PluginID != "" {
		plugin = storage.MustUUID(r.PluginID)
	}
	row, err := q.CreatePublishJob(ctx, dbgen.CreatePublishJobParams{
		ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(p.OrganizationID), AppID: app, PluginID: plugin,
		EnvironmentID: env.ID, Revision: frozen.Revision, SnapshotID: storage.MustUUID(frozen.SnapshotID),
		Label: r.Label, Notes: r.Notes, AcknowledgeWarnings: r.AcknowledgeWarnings,
		ActorKind: p.Kind, ActorID: p.ID, ActorDisplay: p.Display, Companions: companionsJSON,
	})
	if err != nil {
		return PublishJob{}, failure(err, "publish job")
	}
	if err := s.o.Jobs.Enqueue(ctx, tx, Job{OrganizationID: p.OrganizationID, JobID: id}); err != nil {
		return PublishJob{}, fmt.Errorf("release: enqueue the publish: %w", err)
	}
	return jobOf(row), nil
}

// freezeParts freezes the draft being published, at its revision, and the
// current drafts of its companions. Every part is frozen in one order, the
// app-level draft first and then the plugins by ID, so the publishes of one
// release request, started at once, never keep each other's snapshots in
// opposite orders (a deadlock). A companion's empty draft contributes
// nothing, as in sourcesFor.
func (s *Service) freezeParts(ctx context.Context, tx pgx.Tx, r PublishRequest) (document.Frozen, []companion, error) {
	parts := append([]string{r.PluginID}, r.Companions...)
	slices.Sort(parts)
	var own document.Frozen
	companions := []companion{}
	for _, id := range slices.Compact(parts) {
		if id == r.PluginID {
			f, err := s.o.Documents.FreezeDraft(ctx, tx, r.AppID, id, r.Revision)
			if err != nil {
				return document.Frozen{}, nil, err //nolint:wrapcheck // a domain error
			}
			own = f
			continue
		}
		f, err := s.o.Documents.FreezeDraft(ctx, tx, r.AppID, id, 0)
		if code, ok := plxerr.CodeOf(err); ok && code == plxerr.PreconditionFailed {
			continue
		}
		if err != nil {
			return document.Frozen{}, nil, err //nolint:wrapcheck // a domain error
		}
		companions = append(companions, companion{PluginID: id, SnapshotID: f.SnapshotID})
	}
	return own, companions, nil
}

// environment resolves an app and one of its environments.
func (*Service) environment(ctx context.Context, q *dbgen.Queries, appID, envID string) (pgtype.UUID, dbgen.Environment, error) {
	app, err := parseID(appID, "app")
	if err != nil {
		return pgtype.UUID{}, dbgen.Environment{}, err
	}
	eid, err := parseID(envID, "environment")
	if err != nil {
		return pgtype.UUID{}, dbgen.Environment{}, err
	}
	env, err := q.GetEnvironment(ctx, eid)
	if err != nil {
		return pgtype.UUID{}, dbgen.Environment{}, failure(err, "environment")
	}
	if env.AppID != app {
		return pgtype.UUID{}, dbgen.Environment{}, plxerr.New(plxerr.ResourceNotFound, "no such environment in this app")
	}
	return app, env, nil
}

// GetPublishJob returns a publish job.
func (s *Service) GetPublishJob(ctx context.Context, p auth.Principal, jobID string) (PublishJob, error) {
	var out PublishJob
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		row, err := s.jobRow(ctx, dbgen.New(tx), p, jobID)
		out = jobOf(row)
		return err
	})
	return out, err
}

// jobRow reads a job the principal may see.
func (*Service) jobRow(ctx context.Context, q *dbgen.Queries, p auth.Principal, jobID string) (dbgen.PublishJob, error) {
	id, err := parseID(jobID, "publish job")
	if err != nil {
		return dbgen.PublishJob{}, err
	}
	row, err := q.GetPublishJob(ctx, id)
	if err != nil {
		return dbgen.PublishJob{}, failure(err, "publish job")
	}
	if err := authorize(p, auth.PluginRead, storage.ID(row.AppID)); err != nil {
		return dbgen.PublishJob{}, plxerr.New(plxerr.ResourceNotFound, "no such publish job")
	}
	return row, nil
}

// ListPublishJobs lists an app's publish jobs, or one plugin's, newest
// first.
func (s *Service) ListPublishJobs(ctx context.Context, p auth.Principal, appID, pluginID string, before storage.Cursor, size int32) ([]PublishJob, error) {
	if err := authorize(p, auth.PluginRead, appID); err != nil {
		return nil, err
	}
	app, err := parseID(appID, "app")
	if err != nil {
		return nil, err
	}
	var plugin pgtype.UUID
	if pluginID != "" {
		if plugin, err = parseID(pluginID, "plugin"); err != nil {
			return nil, err
		}
	}
	var out []PublishJob
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		t := before.Time
		if t.IsZero() {
			t = s.now().Add(time.Hour)
		}
		rows, err := dbgen.New(tx).ListPublishJobs(ctx, dbgen.ListPublishJobsParams{
			AppID: app, PluginID: plugin, BeforeTime: storage.Timestamp(t), BeforeID: maxUUID(before), PageSize: size,
		})
		if err != nil {
			return failure(err, "publish job")
		}
		for _, r := range rows {
			out = append(out, jobOf(r))
		}
		return nil
	})
	return out, err
}

// maxUUID is the cursor's identifier, or the largest one for a first
// page ordered descending.
func maxUUID(c storage.Cursor) pgtype.UUID {
	if c.ID == "" {
		var u pgtype.UUID
		for i := range u.Bytes {
			u.Bytes[i] = 0xff
		}
		u.Valid = true
		return u
	}
	return storage.MustUUID(c.ID)
}

// CancelPublishJob cancels a job that has not recorded its version.
func (s *Service) CancelPublishJob(ctx context.Context, p auth.Principal, jobID string) (PublishJob, error) {
	var out PublishJob
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		row, err := s.jobRow(ctx, q, p, jobID)
		if err != nil {
			return err
		}
		if err := authorize(p, auth.ReleasePublish, storage.ID(row.AppID)); err != nil {
			return err
		}
		cancelled, err := q.CancelPublishJob(ctx, row.ID)
		if errors.Is(err, pgx.ErrNoRows) {
			return plxerr.New(plxerr.PreconditionFailed, "the publish has already finished")
		}
		if err != nil {
			return failure(err, "publish job")
		}
		out = jobOf(cancelled)
		return s.record(ctx, tx, p, audit.Entry{Action: audit.PublishCancelled, TargetKind: "publish", TargetID: jobID})
	})
	if err == nil {
		s.publishFinished(StateCancelled)
	}
	return out, err
}

// compiled is the outcome of compiling a publish's sources.
type compiled struct {
	result  *compiler.Result
	sources []string
	fsys    fstest.MapFS
	// key is the published plugin's key; "" for the app bundle.
	key string
}

// RunPublish runs a publish job in the worker (SRV-050): it waits for
// the app's assets to be processed, gathers the sources, compiles, checks
// the diagnostics, signs and stores the bundle, and records the version. A diagnostic of severity error, or an
// unacknowledged warning, fails the job with nothing recorded (SRV-051).
// An error returned is one worth retrying; the job stays running. An
// *AssetsPendingError asks the worker to run the job again later.
func (s *Service) RunPublish(ctx context.Context, job Job) error {
	if s.o.Signer == nil {
		return errors.New("release: publishing needs the worker's signer")
	}
	system := auth.System(job.OrganizationID)
	row, env, ok, err := s.claim(ctx, system, job.JobID)
	if !ok {
		return err
	}
	c, err := s.compileJob(ctx, system, row)
	if err != nil {
		return err
	}
	diags, stop, err := s.gatePublish(ctx, system, row, c)
	if err != nil || stop {
		return err
	}
	b := pickBundle(c.result, c.key)
	if b == nil {
		return s.fail(ctx, system, row, append(diags, plxerr.NewDiagnostic(plxerr.PluginNotPublished, plxerr.Location{}, "the compilation produced no bundle for this draft")))
	}
	if err := s.progress(ctx, system, row, "sign"); err != nil {
		return err
	}
	if env.Production && !s.o.ProductionSigning {
		d := plxerr.NewDiagnostic(plxerr.PermissionDenied, plxerr.Location{}, "the signing backend keeps keys on disk and cannot sign for a production environment (SEC-056)")
		return s.fail(ctx, system, row, append(diags, d))
	}
	sig, keyID, err := s.o.Signer.Sign(ctx, env.SigningKeyRef, b.Hash[:])
	if err != nil {
		return fmt.Errorf("release: sign: %w", err)
	}
	if err := s.progress(ctx, system, row, "store"); err != nil {
		return err
	}
	mapSum, err := s.storeOutputs(ctx, c.result, b)
	if err != nil {
		return err
	}
	if err := s.progress(ctx, system, row, "record"); err != nil {
		return err
	}
	return s.recordVersion(ctx, system, row, b, c, versionSignature{sig: sig, keyID: keyID, mapSum: mapSum}, diags)
}

// gatePublish runs the checks between compiling and signing: accessibility,
// goldens, host builds, stored state and unacknowledged warnings. It returns
// the diagnostics to record with the version. When a check refuses the
// publish it fails the job and returns stop, with the result of failing it
// as the error.
func (s *Service) gatePublish(ctx context.Context, system auth.Principal, row dbgen.PublishJob, c compiled) (diags plxerr.Diagnostics, stop bool, err error) {
	if err := s.progress(ctx, system, row, "check"); err != nil {
		return nil, false, err
	}
	diags, err = s.gateAccessibility(ctx, storage.ID(row.AppID), storage.ID(row.EnvironmentID), c.result.Diagnostics)
	if err != nil {
		return nil, false, err
	}
	if diags.HasErrors() {
		return nil, true, s.fail(ctx, system, row, diags)
	}
	if diags, err = s.gateGoldens(ctx, system, row, c, diags); err != nil {
		return nil, false, err
	}
	if diags.HasErrors() {
		return nil, true, s.fail(ctx, system, row, diags)
	}
	if diags, err = s.gateCapabilities(ctx, system, row, c, diags); err != nil {
		return nil, false, err
	}
	if diags.HasErrors() {
		return nil, true, s.fail(ctx, system, row, diags)
	}
	builds, err := s.hostBuildChecks(ctx, system, row, c)
	if err != nil {
		return nil, false, err
	}
	diags = append(slices.Clone(diags), builds...)
	stored, err := s.storedStateChecks(ctx, system, row, c)
	if err != nil {
		return nil, false, err
	}
	if stored.HasErrors() {
		return nil, true, s.fail(ctx, system, row, append(diags, stored...))
	}
	diags = append(diags, stored...)
	diags.Sort()
	if !row.AcknowledgeWarnings && slices.ContainsFunc(diags, func(d plxerr.Diagnostic) bool { return d.Severity == plxerr.SeverityWarning }) {
		d := plxerr.NewDiagnostic(plxerr.WarningsNotAcknowledged, plxerr.Location{}, "the publish found warnings; acknowledge them to publish")
		return nil, true, s.fail(ctx, system, row, append(diags, d))
	}
	return diags, false, nil
}

// storeOutputs stores what a publish produced and returns the source
// map's hash, if there is one: the files the compilation made (icon fonts)
// first, since the bundle lists them and a device that has the bundle may
// ask for them; then the bundle and its source map.
func (s *Service) storeOutputs(ctx context.Context, res *compiler.Result, b *compiler.Bundle) ([]byte, error) {
	if err := s.StoreCompiledFiles(ctx, res.Files); err != nil {
		return nil, err
	}
	if err := s.store(ctx, objects.KindBundle, b.Hash[:], b.Data, bundle.MediaType); err != nil {
		return nil, err
	}
	if b.SourceMap == nil {
		return nil, nil
	}
	sum := sha256.Sum256(b.SourceMap)
	if err := s.store(ctx, objects.KindBundle, sum[:], b.SourceMap, "application/octet-stream"); err != nil {
		return nil, err
	}
	return sum[:], nil
}

// StoreCompiledFiles stores the files a compilation made (the icon fonts)
// under their content address, where devices download them by the hash
// their signed bundles list (AST-001): a publish stores them before its
// bundle, a dev push before it delivers its bundle (ADR-0117). Storing a
// file twice is a no-op.
func (s *Service) StoreCompiledFiles(ctx context.Context, files map[[sha256.Size]byte][]byte) error {
	for sum, data := range files {
		if err := s.store(ctx, objects.KindAsset, sum[:], data, media.TTF); err != nil {
			return err
		}
	}
	return nil
}

// versionSignature is how a version was signed.
type versionSignature struct {
	sig    []byte
	keyID  string
	mapSum []byte
}

// claim starts a job once the app's assets are processed; ok is false
// when there is nothing more to do now: the job has finished, waits for
// assets, or failed waiting.
func (s *Service) claim(ctx context.Context, p auth.Principal, jobID string) (dbgen.PublishJob, dbgen.Environment, bool, error) {
	row, env, err := s.startJob(ctx, p, jobID)
	if err != nil || !row.ID.Valid {
		return row, env, false, err
	}
	done, err := s.awaitAssets(ctx, p, row)
	return row, env, err == nil && !done, err
}

// startJob marks a job running and returns it with its environment; a
// job that has finished, or was cancelled, returns an invalid row.
func (s *Service) startJob(ctx context.Context, p auth.Principal, jobID string) (dbgen.PublishJob, dbgen.Environment, error) {
	var (
		row dbgen.PublishJob
		env dbgen.Environment
	)
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		id, err := parseID(jobID, "publish job")
		if err != nil {
			return err
		}
		r, err := q.ProgressPublishJob(ctx, dbgen.ProgressPublishJobParams{ID: id, Stage: stages[0].name, Percent: stages[0].percent})
		if errors.Is(err, pgx.ErrNoRows) {
			return nil // finished or cancelled: nothing to do
		}
		if err != nil {
			return failure(err, "publish job")
		}
		if env, err = q.GetEnvironment(ctx, r.EnvironmentID); err != nil {
			return failure(err, "environment")
		}
		row = r
		return nil
	})
	return row, env, err
}

// progress moves a job to a stage.
func (s *Service) progress(ctx context.Context, p auth.Principal, row dbgen.PublishJob, stage string) error {
	var percent int32
	for _, st := range stages {
		if st.name == stage {
			percent = st.percent
		}
	}
	return s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		_, err := dbgen.New(tx).ProgressPublishJob(ctx, dbgen.ProgressPublishJobParams{ID: row.ID, Stage: stage, Percent: percent})
		if errors.Is(err, pgx.ErrNoRows) {
			return errCancelled
		}
		return err //nolint:wrapcheck // examined by the caller
	})
}

// assetPoll is how long a publish waiting for assets sleeps between
// checks: short against transcoding, which takes seconds per image.
const assetPoll = 2 * time.Second

// AssetsPendingError reports that a publish is waiting for the app's
// assets; the worker runs the job again after RetryAfter.
type AssetsPendingError struct {
	// Pending is the number of assets not processed yet.
	Pending int64
	// RetryAfter is when to check again.
	RetryAfter time.Duration
}

func (e *AssetsPendingError) Error() string {
	return fmt.Sprintf("release: %d assets are still being processed; retry in %s", e.Pending, e.RetryAfter)
}

// awaitAssets holds a publish until every image asset of the app has its
// variants (CMP-030). The compiler lists the variants that exist when it
// runs, so a bundle compiled before an asset job finished would differ
// from the one a release's recompilation produces (REL-003). The wait is
// bounded by publish.assetWait from when the job was queued, after which
// the job fails with PLX-8053; done reports that it did.
func (s *Service) awaitAssets(ctx context.Context, p auth.Principal, row dbgen.PublishJob) (done bool, err error) {
	var pending int64
	if err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		pending, err = s.o.Documents.PendingAssets(ctx, tx, storage.ID(row.AppID))
		return err //nolint:wrapcheck // a domain error
	}); err != nil || pending == 0 {
		return false, err
	}
	wait := time.Duration(s.o.Limits.Get(limits.PublishAssetWait)) * time.Millisecond
	left := wait - s.now().Sub(storage.Time(row.CreatedAt))
	if left <= 0 {
		d := plxerr.NewDiagnostic(plxerr.AssetsNotReady, plxerr.Location{File: "assets/index.json"},
			"%d assets of the app were still being processed after %s", pending, wait)
		return true, s.fail(ctx, p, row, plxerr.Diagnostics{d})
	}
	if err := s.progress(ctx, p, row, "assets"); err != nil {
		return false, err
	}
	return false, &AssetsPendingError{Pending: pending, RetryAfter: min(assetPoll, left)}
}

// errCancelled stops a job that was cancelled while it ran.
var errCancelled = errors.New("release: the publish was cancelled")

// compileJob gathers a publish's sources and compiles them. The draft
// being published is at its frozen snapshot, and so is each companion (the
// other parts of its release request); the app-level documents and every
// other plugin are at their newest published versions, or their current
// drafts if they have none, so the version is compiled against what a
// release would hold (REL-003).
func (s *Service) compileJob(ctx context.Context, p auth.Principal, row dbgen.PublishJob) (compiled, error) {
	var (
		out  compiled
		opts compiler.Options
	)
	appID := storage.ID(row.AppID)
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		sources, err := s.sourcesFor(ctx, tx, row)
		if err != nil {
			return err
		}
		fsys, err := s.o.Documents.SourceFiles(ctx, tx, appID, sources)
		if err != nil {
			return err //nolint:wrapcheck // a domain error
		}
		opts, err = s.compileOptions(ctx, tx, p.OrganizationID, appID, storage.ID(row.EnvironmentID), storage.ID(row.PluginID))
		if err != nil {
			return err
		}
		out = compiled{sources: sources, fsys: fsys}
		if row.PluginID.Valid {
			pl, err := dbgen.New(tx).GetPlugin(ctx, row.PluginID)
			if err != nil {
				return failure(err, "plugin")
			}
			out.key = pl.Key
		}
		return nil
	})
	if err != nil {
		return compiled{}, err
	}
	// FN-051: compiling links the device functions of the plugins on the
	// builder, which takes minutes, so it runs after the transaction ends.
	out.result = compiler.Compile(out.fsys, opts)
	return out, s.progress(ctx, p, row, "compile")
}

// sourcesFor lists the snapshots a publish compiles.
func (s *Service) sourcesFor(ctx context.Context, tx pgx.Tx, row dbgen.PublishJob) ([]string, error) {
	q := dbgen.New(tx)
	appID := storage.ID(row.AppID)
	companions, err := companionsOf(row)
	if err != nil {
		return nil, err
	}
	sources := []string{}
	pick := func(pluginID string, plugin pgtype.UUID) error {
		if plugin == row.PluginID {
			sources = append(sources, storage.ID(row.SnapshotID))
			return nil
		}
		if snapshot, ok := companions[pluginID]; ok {
			sources = append(sources, snapshot)
			return nil
		}
		v, err := q.LatestVersion(ctx, dbgen.LatestVersionParams{AppID: row.AppID, PluginID: plugin})
		if err == nil {
			sources = append(sources, storage.ID(v.SourceSnapshotID))
			return nil
		}
		if !errors.Is(err, pgx.ErrNoRows) {
			return failure(err, "version")
		}
		frozen, err := s.o.Documents.FreezeDraft(ctx, tx, appID, pluginID, 0)
		if code, ok := plxerr.CodeOf(err); ok && code == plxerr.PreconditionFailed {
			return nil // an empty draft contributes nothing
		}
		if err != nil {
			return err //nolint:wrapcheck // a domain error
		}
		sources = append(sources, frozen.SnapshotID)
		return nil
	}
	if err := pick("", pgtype.UUID{}); err != nil {
		return nil, err
	}
	plugins, err := q.ListAllPlugins(ctx, row.AppID)
	if err != nil {
		return nil, failure(err, "plugin")
	}
	for _, pl := range plugins {
		if err := pick(storage.ID(pl.ID), pl.ID); err != nil {
			return nil, err
		}
	}
	return sources, nil
}

// companionsOf reads the snapshots a job's companions are compiled at, by
// plugin ID (empty for the app-level draft).
func companionsOf(row dbgen.PublishJob) (map[string]string, error) {
	var list []companion
	if err := json.Unmarshal(row.Companions, &list); err != nil {
		return nil, fmt.Errorf("release: read the companions of publish %s: %w", storage.ID(row.ID), err)
	}
	out := make(map[string]string, len(list))
	for _, c := range list {
		out[c.PluginID] = c.SnapshotID
	}
	return out, nil
}

// compileOptions are the options of a publish or release: release mode,
// the app's (or plugin's) limits, the asset pipeline's variants, and the
// functions deployed in the environment with the modules that link a
// plugin's device functions (FN-006, FN-051, ACT-001).
func (s *Service) compileOptions(ctx context.Context, tx pgx.Tx, orgID, appID, environmentID, pluginID string) (compiler.Options, error) {
	lim, err := s.o.Tenancy.Effective(ctx, tx, orgID, appID, pluginID)
	if err != nil {
		return compiler.Options{}, fmt.Errorf("release: %w", err)
	}
	variants, err := s.o.Documents.AssetVariants(ctx, tx, appID)
	if err != nil {
		return compiler.Options{}, err //nolint:wrapcheck // a domain error
	}
	opts := compiler.DefaultOptions()
	opts.Limits, opts.Version, opts.AssetVariants, opts.IconFont = lim, s.o.CompilerVersion, variants, fonts.Build
	eid, err := parseID(environmentID, "environment")
	if err != nil {
		return compiler.Options{}, err
	}
	env, err := dbgen.New(tx).GetEnvironment(ctx, eid)
	if err != nil {
		return compiler.Options{}, failure(err, "environment")
	}
	opts.Production = env.Production
	if s.o.Functions != nil {
		if opts.Functions, err = s.o.Functions.Catalogue(ctx, orgID, appID, environmentID); err != nil {
			return compiler.Options{}, fmt.Errorf("release: %w", err)
		}
		opts.DeviceModules = s.o.Functions.DeviceModules(ctx, orgID, appID, environmentID)
	}
	return opts, nil
}

// CompileOptions are the options a compilation for an environment of an app
// runs with: the limits in force, the asset variants, the functions deployed
// in the environment and the environment's production flag. The caller sets
// the mode. A dev session compiles with them (DEV-010).
func (s *Service) CompileOptions(ctx context.Context, tx pgx.Tx, orgID, appID, environmentID string) (compiler.Options, error) {
	return s.compileOptions(ctx, tx, orgID, appID, environmentID, "")
}

// pickBundle returns the bundle of a plugin key, or the app bundle.
func pickBundle(res *compiler.Result, key string) *compiler.Bundle {
	if key == "" {
		return res.App
	}
	for _, b := range res.Plugins {
		if b.Key == key {
			return b
		}
	}
	return nil
}

// store puts an object under a hash: a bundle's is its bundle hash
// (BND-005), which versions and manifests name it by.
func (s *Service) store(ctx context.Context, kind objects.Kind, sum, data []byte, mediaType string) error {
	key, err := objects.Key(kind, hex.EncodeToString(sum))
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	if _, err := s.o.Objects.Put(ctx, key, data, mediaType); err != nil {
		return fmt.Errorf("release: store: %w", err)
	}
	return nil
}

// recordVersion records a published version and finishes the job, in
// one transaction: until it commits, nothing of the publish is visible.
func (s *Service) recordVersion(ctx context.Context, p auth.Principal, row dbgen.PublishJob, b *compiler.Bundle, c compiled, sig versionSignature, diags plxerr.Diagnostics) error {
	succeeded := false
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		succeeded, err = s.recordVersionTx(ctx, tx, p, row, b, c, sig, diags)
		return err
	})
	if err == nil && succeeded {
		s.publishFinished(StateSucceeded)
	}
	return err
}

// recordVersionTx inserts the version, finishes the job and queues what
// follows from the publish, in the transaction of the request. It reports
// false when the job was cancelled while it ran, and records nothing then.
func (s *Service) recordVersionTx(ctx context.Context, tx pgx.Tx, p auth.Principal, row dbgen.PublishJob, b *compiler.Bundle, c compiled, sig versionSignature, diags plxerr.Diagnostics) (bool, error) {
	q := dbgen.New(tx)
	if _, err := q.LockApp(ctx, row.AppID); err != nil {
		return false, failure(err, "app")
	}
	current, err := q.GetPublishJobForUpdate(ctx, row.ID)
	if err != nil {
		return false, failure(err, "publish job")
	}
	if current.State != StateRunning {
		return false, nil // cancelled while it ran
	}
	id, next, err := s.insertVersion(ctx, q, row, b, c, sig)
	if err != nil {
		return false, err
	}
	uses, err := encodeUses(compiler.NativeUses(c.result, draftFiles(c.key)))
	if err != nil {
		return false, err
	}
	if err := q.SetVersionNativeUses(ctx, dbgen.SetVersionNativeUsesParams{ID: storage.MustUUID(id), NativeUses: uses}); err != nil {
		return false, failure(err, "version")
	}
	// Who may download the version's files follows from the releases that
	// will hold it (ADR-0117).
	if err := s.recordAssets(ctx, q, storage.MustUUID(id), b.Data); err != nil {
		return false, err
	}
	if err := s.finishTx(ctx, q, row, StateSucceeded, diags, next); err != nil {
		return false, err
	}
	if err := s.enqueueDeltas(ctx, tx, p.OrganizationID, storage.ID(row.AppID), c.key, b.Hash[:]); err != nil {
		return true, err
	}
	return true, s.announceVersion(ctx, tx, p, row, b, id, next)
}

// announceVersion tells the publish listener about a new version and audits
// it.
func (s *Service) announceVersion(ctx context.Context, tx pgx.Tx, p auth.Principal, row dbgen.PublishJob, b *compiler.Bundle, id string, next int64) error {
	summary := fmt.Sprintf("%s version %d", keyOrApp(b.Key, row), next)
	if s.o.Published != nil {
		if err := s.o.Published.Published(ctx, tx, p.OrganizationID, storage.ID(row.AppID), id, summary, row.ActorID, row.ActorDisplay); err != nil {
			return fmt.Errorf("release: %w", err)
		}
	}
	actor := auth.Principal{Identity: auth.Identity{Kind: row.ActorKind, ID: row.ActorID, Display: row.ActorDisplay}, OrganizationID: p.OrganizationID}
	return s.record(ctx, tx, actor, audit.Entry{
		Action: audit.VersionPublished, TargetKind: "version", TargetID: id,
		AfterHash: hex.EncodeToString(b.Hash[:]), Detail: summary,
	})
}

// insertVersion records the next version of a job's draft.
func (s *Service) insertVersion(ctx context.Context, q *dbgen.Queries, row dbgen.PublishJob, b *compiler.Bundle, c compiled, sig versionSignature) (string, int64, error) {
	next, err := q.NextVersion(ctx, dbgen.NextVersionParams{AppID: row.AppID, PluginID: row.PluginID})
	if err != nil {
		return "", 0, failure(err, "version")
	}
	id, err := s.newID()
	if err != nil {
		return "", 0, err
	}
	sources := make([]pgtype.UUID, len(c.sources))
	for i, src := range c.sources {
		sources[i] = storage.MustUUID(src)
	}
	if _, err := q.InsertPluginVersion(ctx, dbgen.InsertPluginVersionParams{
		ID: storage.MustUUID(id), OrganizationID: row.OrganizationID, AppID: row.AppID, PluginID: row.PluginID,
		PluginKey: c.key, Version: next, Label: row.Label, Notes: row.Notes,
		BundleSha256: b.Hash[:], BundleSize: int64(len(b.Data)), SourceMapSha256: sig.mapSum,
		RequiredFeatures: nonNilStrings(b.Features), MinRuntime: minRuntime(c.fsys),
		Signature: sig.sig, KeyID: sig.keyID, Algorithm: signing.Algorithm, EnvironmentID: row.EnvironmentID,
		SourceSnapshotID: row.SnapshotID, Sources: sources,
		PublishedByKind: row.ActorKind, PublishedByID: row.ActorID, PublishedBy: row.ActorDisplay,
	}); err != nil {
		return "", 0, failure(err, "version")
	}
	if row.PluginID.Valid {
		if err := q.SetPluginVersion(ctx, dbgen.SetPluginVersionParams{ID: row.PluginID, LatestVersion: next}); err != nil {
			return "", 0, failure(err, "plugin")
		}
	}
	return id, next, nil
}

// keyOrApp names what was published.
func keyOrApp(key string, row dbgen.PublishJob) string {
	if row.PluginID.Valid {
		return "plugin " + key
	}
	return "app bundle"
}

// fail ends a job without a version.
func (s *Service) fail(ctx context.Context, p auth.Principal, row dbgen.PublishJob, diags plxerr.Diagnostics) error {
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		return s.finishTx(ctx, dbgen.New(tx), row, StateFailed, diags, 0)
	})
	if err == nil {
		s.publishFinished(StateFailed)
	}
	return err
}

// publishFinished counts a publish job that ended, once its transaction
// committed (plux_publish_jobs_total, the publish SLO of OBS-005).
func (s *Service) publishFinished(state string) {
	if s.o.Metrics != nil {
		s.o.Metrics.PublishFinished(state)
	}
}

// finishTx ends a job in the caller's transaction.
func (*Service) finishTx(ctx context.Context, q *dbgen.Queries, row dbgen.PublishJob, state string, diags plxerr.Diagnostics, version int64) error {
	encoded, err := json.Marshal(nonNilDiags(diags))
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	stage, percent := "done", int32(100)
	if state != StateSucceeded {
		stage, percent = "check", 60
	}
	if _, err := q.FinishPublishJob(ctx, dbgen.FinishPublishJobParams{
		ID: row.ID, State: state, Stage: stage, Percent: percent, Diagnostics: encoded, Version: version,
	}); err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return failure(err, "publish job")
	}
	return nil
}

// minRuntime is the app's minimum runtime version from its sources.
func minRuntime(fsys fstest.MapFS) string {
	f, ok := fsys["app.json"]
	if !ok {
		return ""
	}
	var app struct {
		MinRuntimeVersion string `json:"minRuntimeVersion"`
	}
	_ = json.Unmarshal(f.Data, &app) //nolint:errcheck // validated by the compiler
	return app.MinRuntimeVersion
}

func nonNilStrings(s []string) []string {
	if s == nil {
		return []string{}
	}
	return s
}

func nonNilDiags(d plxerr.Diagnostics) plxerr.Diagnostics {
	if d == nil {
		return plxerr.Diagnostics{}
	}
	return d
}

// jobOf converts a stored job.
func jobOf(r dbgen.PublishJob) PublishJob {
	j := PublishJob{
		ID: storage.ID(r.ID), AppID: storage.ID(r.AppID), PluginID: storage.ID(r.PluginID),
		EnvironmentID: storage.ID(r.EnvironmentID), Revision: r.Revision, SnapshotID: storage.ID(r.SnapshotID),
		State: r.State, Stage: r.Stage, Percent: r.Percent, Version: r.Version,
		Actor:     audit.Actor{Kind: r.ActorKind, ID: r.ActorID, Display: r.ActorDisplay},
		CreatedAt: storage.Time(r.CreatedAt), FinishedAt: storage.Time(r.FinishedAt),
	}
	_ = json.Unmarshal(r.Diagnostics, &j.Diagnostics) //nolint:errcheck // written by this package
	return j
}

// hostBuildChecks checks the native routes, slots and custom actions the
// published draft uses against the catalogue of every host build of the
// app (WGT-032): what a build lacks is a warning at the use's JSON path,
// which the publisher acknowledges; that build's devices keep the newest
// release they can run (REL-080). The optional packages the draft's device
// actions need are checked the same way against the packages each build's
// catalogue records (RT-060).
func (s *Service) hostBuildChecks(ctx context.Context, p auth.Principal, row dbgen.PublishJob, c compiled) (plxerr.Diagnostics, error) {
	var out plxerr.Diagnostics
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		builds, err := catalogues(ctx, dbgen.New(tx), row.AppID)
		if err != nil {
			return err
		}
		for _, b := range builds {
			out = append(out, compiler.HostBuildIncompatibilities(c.result, draftFiles(c.key), b.build, b.catalogue)...)
			out = append(out, compiler.HostBuildLacksPackages(c.result, draftFiles(c.key), b.build, b.catalogue)...)
		}
		return nil
	})
	return out, err
}

// storedStateChecks compares what devices store of the published bundle
// with the bundle's newest version a release holds, which is what devices
// store now (STA-040): a session, persisted or secure state entry whose type
// changed needs a migration from the previous type or a reset, and a changed
// collection needs a new version, a plan where data would be lost, and a
// warning the publisher acknowledges (DB-005). A version no release holds —
// built for a request that was cancelled — reached no device and does not
// count (build log row 298). A bundle no release holds yet needs nothing.
func (s *Service) storedStateChecks(ctx context.Context, p auth.Principal, row dbgen.PublishJob, c compiled) (plxerr.Diagnostics, error) {
	data, err := s.previousBundle(ctx, p, row)
	if err != nil || data == nil {
		return nil, err
	}
	before, err := compiler.StoredState(data)
	if err != nil {
		return nil, fmt.Errorf("release: the previous bundle: %w", err)
	}
	collections, err := compiler.StoredCollections(data)
	if err != nil {
		return nil, fmt.Errorf("release: the previous bundle: %w", err)
	}
	out := compiler.CheckStoredState(before, c.result.StoredState[c.key])
	return append(out, compiler.CheckCollections(collections, c.result.Collections[c.key])...), nil
}

// previousBundle reads the bundle's latest version, or nil for the first
// version.
func (s *Service) previousBundle(ctx context.Context, p auth.Principal, row dbgen.PublishJob) ([]byte, error) {
	var prev []byte
	if err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		v, err := dbgen.New(tx).LatestReleasedVersion(ctx, dbgen.LatestReleasedVersionParams{AppID: row.AppID, PluginID: row.PluginID})
		if errors.Is(err, pgx.ErrNoRows) {
			return nil
		}
		if err != nil {
			return failure(err, "version")
		}
		prev = v.BundleSha256
		return nil
	}); err != nil || prev == nil {
		return nil, err
	}
	key, err := objects.Key(objects.KindBundle, hex.EncodeToString(prev))
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	data, _, err := s.o.Objects.Get(ctx, key)
	if err != nil {
		return nil, fmt.Errorf("release: the previous bundle: %w", err)
	}
	return data, nil
}

// draftFiles accepts the files of the draft a publish records: a plugin's
// directory, or, for the app bundle, everything outside the plugins.
func draftFiles(key string) func(string) bool {
	if key == "" {
		return func(f string) bool { return !strings.HasPrefix(f, "plugins/") }
	}
	prefix := "plugins/" + key + "/"
	return func(f string) bool { return strings.HasPrefix(f, prefix) }
}
