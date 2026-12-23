// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"bytes"
	"context"
	"encoding/hex"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/breakglass"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Version is an immutable published bundle (REL-001): a plugin's, or the
// app's own when PluginID is empty.
type Version struct {
	ID               string
	AppID            string
	PluginID         string
	PluginKey        string
	Version          int64
	Label            string
	Notes            string
	BundleSHA256     string
	BundleSize       int64
	RequiredFeatures []string
	MinRuntime       string
	Signature        []byte
	KeyID            string
	Algorithm        string
	SourceSnapshotID string
	PublishedBy      audit.Actor
	CreatedAt        time.Time
	// Released says whether a release holds the version; set by
	// ListVersions only.
	Released bool
}

// Release is an immutable set of one version per active plugin and one
// app bundle (REL-002).
type Release struct {
	ID               string
	AppID            string
	EnvironmentID    string
	Sequence         int64
	AppVersionID     string
	VersionIDs       []string
	AppBundleSHA256  string
	AppBundleSize    int64
	RollbackOf       int64
	Notes            string
	MinRuntime       string
	RequiredFeatures []string
	Size             int64
	// Confidential is true when the release is delivered encrypted
	// (SEC-053).
	Confidential bool
	// Functions are the function versions the release pins (FN-006),
	// sorted by name.
	Functions []Function
	CreatedBy audit.Actor
	CreatedAt time.Time
}

// CreateRelease creates an app release in an environment from a version
// of every active plugin and of the app bundle (REL-002). A plugin not
// named keeps the version of the environment's last release, or takes
// its newest; the key "" names the app bundle's version. The whole set
// is compiled again from the versions' sources: an unresolved reference,
// or a version whose bundle those sources would not reproduce, stops the
// release, reported as diagnostics (REL-003). WithConfidential asks for a
// release delivered encrypted, which the environment's confidentialBundles
// setting allows or implies (SEC-053).
func (s *Service) CreateRelease(ctx context.Context, p auth.Principal, appID, envID string, chosen map[string]int64, notes string, opts ...CreateOption) (Release, plxerr.Diagnostics, error) {
	if err := authorize(p, auth.ReleasePublish, appID); err != nil {
		return Release{}, nil, err
	}
	var o createOptions
	for _, apply := range opts {
		apply(&o)
	}
	var (
		out   Release
		diags plxerr.Diagnostics
	)
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		app, env, err := s.environment(ctx, q, appID, envID)
		if err != nil {
			return err
		}
		if _, err := q.LockApp(ctx, app); err != nil {
			return failure(err, "app")
		}
		versions, missing, err := s.chooseVersions(ctx, q, app, env, chosen)
		if err != nil || len(missing) > 0 {
			diags = missing
			return err
		}
		var (
			grants  []functionGrant
			reports map[ReportKind][]byte
		)
		if diags, grants, reports, err = s.validateSet(ctx, tx, p, appID, env.ID, versions); err != nil || diags.HasErrors() {
			return err
		}
		confidential, err := s.confidentialFor(ctx, tx, p.OrganizationID, env, versions, o.confidential)
		if err != nil {
			return err
		}
		out, err = s.insertRelease(ctx, tx, p, env, versions, 0, notes, confidential)
		if err != nil {
			return err
		}
		row, err := q.GetRelease(ctx, dbgen.GetReleaseParams{AppID: app, Sequence: out.Sequence})
		if err != nil {
			return failure(err, "release")
		}
		out.Functions, err = s.completeRelease(ctx, tx, env, row, reports, grants)
		return err
	})
	return out, diags, err
}

// completeRelease stores what belongs to a release just made: its reports,
// the functions it pins, which it returns, and last who may download its
// objects (place).
func (s *Service) completeRelease(ctx context.Context, tx pgx.Tx, env dbgen.Environment, row dbgen.Release, reports map[ReportKind][]byte, grants []functionGrant) ([]Function, error) {
	q := dbgen.New(tx)
	if err := storeReports(ctx, q, row, reports); err != nil {
		return nil, err
	}
	functions, err := s.pinFunctions(ctx, tx, env, row.ID, grants)
	if err != nil {
		return nil, err
	}
	return functions, s.place(ctx, q, env.OrganizationID, placement{release: row, env: env})
}

// CheckRelease runs the checks CreateRelease makes of a set of versions in an
// environment — the versions exist, the set is consistent, the environment
// serves what it reaches (its gateway upstreams, its functions) — and makes
// nothing: the publish flow asks it when a request is targeted, so that a
// release that cannot be made says so before approval (build log row 301).
func (s *Service) CheckRelease(ctx context.Context, p auth.Principal, appID, envID string, chosen map[string]int64) (plxerr.Diagnostics, error) {
	if err := authorize(p, auth.ReleasePublish, appID); err != nil {
		return nil, err
	}
	var diags plxerr.Diagnostics
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		app, env, err := s.environment(ctx, q, appID, envID)
		if err != nil {
			return err
		}
		versions, missing, err := s.chooseVersions(ctx, q, app, env, chosen)
		if err != nil || len(missing) > 0 {
			diags = missing
			return err
		}
		diags, _, _, err = s.validateSet(ctx, tx, p, appID, env.ID, versions)
		return err
	})
	return diags, err
}

// chooseVersions picks the version of the app bundle and of every active
// plugin; plugins with none are reported.
func (s *Service) chooseVersions(ctx context.Context, q *dbgen.Queries, app pgtype.UUID, env dbgen.Environment, chosen map[string]int64) ([]dbgen.PluginVersion, plxerr.Diagnostics, error) {
	base := map[string]int64{}
	if last, err := q.LatestReleaseInEnvironment(ctx, dbgen.LatestReleaseInEnvironmentParams{AppID: app, EnvironmentID: env.ID}); err == nil {
		vs, err := q.ListReleaseVersions(ctx, last.ID)
		if err != nil {
			return nil, nil, failure(err, "release")
		}
		for _, v := range vs {
			base[v.PluginKey] = v.Version
		}
	} else if !errors.Is(err, pgx.ErrNoRows) {
		return nil, nil, failure(err, "release")
	}
	plugins, err := q.ListAllPlugins(ctx, app)
	if err != nil {
		return nil, nil, failure(err, "plugin")
	}
	known := map[string]pgtype.UUID{"": {}}
	for _, pl := range plugins {
		known[pl.Key] = pl.ID
	}
	for key := range chosen {
		if _, ok := known[key]; !ok {
			return nil, nil, plxerr.New(plxerr.ResourceNotFound, "the app has no plugin %q", key)
		}
	}
	var (
		out     []dbgen.PluginVersion
		missing plxerr.Diagnostics
	)
	for _, key := range slices.Sorted(maps.Keys(known)) {
		v, err := s.versionFor(ctx, q, app, known[key], key, chosen, base)
		switch {
		case errors.Is(err, pgx.ErrNoRows):
			what := "plugin " + key
			if key == "" {
				what = "the app bundle"
			}
			missing = append(missing, plxerr.NewDiagnostic(plxerr.PluginNotPublished, plxerr.Location{}, "%s has no published version", what))
		case err != nil:
			return nil, nil, failure(err, "version")
		default:
			out = append(out, v)
		}
	}
	return out, missing, nil
}

// versionFor returns the version a release takes for one key: the one
// asked for, else the environment's last release's, else the newest.
func (*Service) versionFor(ctx context.Context, q *dbgen.Queries, app, plugin pgtype.UUID, key string, chosen, base map[string]int64) (dbgen.PluginVersion, error) {
	if n, ok := chosen[key]; ok {
		return q.GetVersion(ctx, dbgen.GetVersionParams{AppID: app, PluginID: plugin, Version: n}) //nolint:wrapcheck // examined by the caller
	}
	if n, ok := base[key]; ok {
		return q.GetVersion(ctx, dbgen.GetVersionParams{AppID: app, PluginID: plugin, Version: n}) //nolint:wrapcheck // examined by the caller
	}
	return q.LatestVersion(ctx, dbgen.LatestVersionParams{AppID: app, PluginID: plugin}) //nolint:wrapcheck // examined by the caller
}

// validateSet compiles a set of versions from their sources and checks
// that every bundle it produces is the one each version stored, and that
// the data sources that go through the gateway are matched by the
// environment's registered upstreams (SEC-030, SEC-031).
func (s *Service) validateSet(ctx context.Context, tx pgx.Tx, p auth.Principal, appID string, environment pgtype.UUID, versions []dbgen.PluginVersion) (plxerr.Diagnostics, []functionGrant, map[ReportKind][]byte, error) {
	res, opts, err := s.compileSet(ctx, tx, p.OrganizationID, appID, environment, versions)
	if err != nil {
		return nil, nil, nil, err
	}
	diags, err := s.gateAccessibility(ctx, appID, storage.ID(environment), res.Diagnostics)
	if err != nil {
		return nil, nil, nil, err
	}
	if diags.HasErrors() {
		return diags, nil, nil, nil
	}
	if s.o.Gateway != nil {
		upstreams, err := s.o.Gateway.UpstreamsOf(ctx, tx, storage.ID(environment))
		if err != nil {
			return nil, nil, nil, err //nolint:wrapcheck // a domain error
		}
		if gw := gateway.CheckSources(res.GatewaySources, upstreams); len(gw) > 0 {
			return append(diags, gw...), nil, nil, nil
		}
	}
	produced := map[string]*compiler.Bundle{"": res.App}
	for _, b := range res.Plugins {
		produced[b.Key] = b
	}
	for _, v := range versions {
		b := produced[v.PluginKey]
		if b == nil || !bytes.Equal(b.Hash[:], v.BundleSha256) {
			diags = append(diags, plxerr.NewDiagnostic(plxerr.ReleaseInconsistent, plxerr.Location{},
				"%s version %d was compiled against other sources than this release's; publish it again", nameOf(v), v.Version))
		}
	}
	reports, err := canonicalReports(res)
	if err != nil {
		return nil, nil, nil, err
	}
	return diags, grantsOf(res, opts.Functions), reports, nil
}

// compileSet compiles the sources of a set of versions for an environment.
func (s *Service) compileSet(ctx context.Context, tx pgx.Tx, organizationID, appID string, environment pgtype.UUID, versions []dbgen.PluginVersion) (*compiler.Result, compiler.Options, error) {
	fsys, err := s.o.Documents.SourceFiles(ctx, tx, appID, sourcesOf(versions))
	if err != nil {
		return nil, compiler.Options{}, err //nolint:wrapcheck // a domain error
	}
	opts, err := s.compileOptions(ctx, tx, organizationID, appID, storage.ID(environment), "")
	if err != nil {
		return nil, compiler.Options{}, err
	}
	return compiler.Compile(fsys, opts), opts, nil
}

// nameOf names a version's bundle in messages.
func nameOf(v dbgen.PluginVersion) string {
	if !v.PluginID.Valid {
		return "the app bundle"
	}
	return "plugin " + v.PluginKey
}

// versionSummary is what a release takes from the versions it holds.
type versionSummary struct {
	appVersion pgtype.UUID
	size       int64
	minRuntime string
	features   map[string]bool
}

// summarise adds up a release's versions: the app bundle's, the total
// size, the newest runtime they need and the features they require.
func summarise(versions []dbgen.PluginVersion) versionSummary {
	sum := versionSummary{features: map[string]bool{}}
	for _, v := range versions {
		if !v.PluginID.Valid {
			sum.appVersion = v.ID
		}
		sum.size += v.BundleSize
		if semverLess(sum.minRuntime, v.MinRuntime) {
			sum.minRuntime = v.MinRuntime
		}
		for _, f := range v.RequiredFeatures {
			sum.features[f] = true
		}
	}
	return sum
}

// insertRelease records a release with the next sequence of the app.
func (s *Service) insertRelease(ctx context.Context, tx pgx.Tx, p auth.Principal, env dbgen.Environment, versions []dbgen.PluginVersion, rollbackOf int64, notes string, confidential bool) (Release, error) {
	q := dbgen.New(tx)
	seq, err := q.NextReleaseSequence(ctx, env.AppID)
	if err != nil {
		return Release{}, failure(err, "release")
	}
	id, err := s.newID()
	if err != nil {
		return Release{}, err
	}
	sum := summarise(versions)
	row, err := q.InsertRelease(ctx, dbgen.InsertReleaseParams{
		ID: storage.MustUUID(id), OrganizationID: env.OrganizationID, AppID: env.AppID, EnvironmentID: env.ID,
		Sequence: seq, AppVersionID: sum.appVersion, RollbackOf: rollbackOf, Notes: notes,
		MinRuntime: sum.minRuntime, RequiredFeatures: nonNilStrings(slices.Sorted(maps.Keys(sum.features))), Size: sum.size,
		CreatedByKind: p.Kind, CreatedByID: p.ID, CreatedBy: p.Display,
	})
	if err != nil {
		return Release{}, failure(err, "release")
	}
	for _, v := range versions {
		if err := q.InsertReleaseVersion(ctx, dbgen.InsertReleaseVersionParams{ReleaseID: row.ID, OrganizationID: env.OrganizationID, PluginVersionID: v.ID}); err != nil {
			return Release{}, failure(err, "release")
		}
	}
	if confidential {
		if err := q.SetReleaseConfidential(ctx, row.ID); err != nil {
			return Release{}, failure(err, "release")
		}
		row.Confidential = true
	}
	// The native entries the release uses decide which host builds can
	// run it (REL-080).
	all, err := unionUses(versions)
	if err != nil {
		return Release{}, err
	}
	uses, err := encodeUses(all)
	if err != nil {
		return Release{}, err
	}
	if err := q.SetReleaseNativeUses(ctx, dbgen.SetReleaseNativeUsesParams{ID: row.ID, NativeUses: uses}); err != nil {
		return Release{}, failure(err, "release")
	}
	action := audit.ReleaseCreated
	if rollbackOf > 0 {
		action = audit.ReleaseRolledBack
	}
	detail := "sequence " + strconv.FormatInt(seq, 10)
	if confidential {
		detail += ", confidential"
	}
	if err := s.record(ctx, tx, p, audit.Entry{Action: action, TargetKind: "release", TargetID: id, Detail: detail}); err != nil {
		return Release{}, err
	}
	return releaseOf(row, versions), nil
}

// GetRelease returns a release with its versions.
func (s *Service) GetRelease(ctx context.Context, p auth.Principal, appID string, sequence int64) (Release, []Version, error) {
	if err := authorize(p, auth.PluginRead, appID); err != nil {
		return Release{}, nil, err
	}
	var (
		out      Release
		versions []Version
	)
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		row, vs, err := s.releaseRow(ctx, q, appID, sequence)
		if err != nil {
			return err
		}
		out = releaseOf(row, vs)
		for _, v := range vs {
			versions = append(versions, versionOf(v))
		}
		return withFunctions(ctx, q, &out, row.ID)
	})
	return out, versions, err
}

// releaseRow reads a release and its versions.
func (*Service) releaseRow(ctx context.Context, q *dbgen.Queries, appID string, sequence int64) (dbgen.Release, []dbgen.PluginVersion, error) {
	app, err := parseID(appID, "app")
	if err != nil {
		return dbgen.Release{}, nil, err
	}
	row, err := q.GetRelease(ctx, dbgen.GetReleaseParams{AppID: app, Sequence: sequence})
	if err != nil {
		return dbgen.Release{}, nil, failure(err, "release")
	}
	vs, err := q.ListReleaseVersions(ctx, row.ID)
	if err != nil {
		return dbgen.Release{}, nil, failure(err, "release")
	}
	return row, vs, nil
}

// ListReleases lists an app's releases newest first, or one environment's:
// those made in it, promoted to one of its channels, pointed at by one of
// them now or rolled out on one (build log row 322); before is the sequence
// to continue before.
func (s *Service) ListReleases(ctx context.Context, p auth.Principal, appID, envID string, before int64, size int32) ([]Release, error) {
	if err := authorize(p, auth.PluginRead, appID); err != nil {
		return nil, err
	}
	app, err := parseID(appID, "app")
	if err != nil {
		return nil, err
	}
	var env pgtype.UUID
	if envID != "" {
		if env, err = parseID(envID, "environment"); err != nil {
			return nil, err
		}
	}
	if before <= 0 {
		before = 1 << 62
	}
	var out []Release
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		rows, err := q.ListReleases(ctx, dbgen.ListReleasesParams{AppID: app, EnvironmentID: env, BeforeSequence: before, PageSize: size})
		if err != nil {
			return failure(err, "release")
		}
		ids := make([]pgtype.UUID, len(rows))
		for i, r := range rows {
			ids[i] = r.ID
			vs, err := q.ListReleaseVersions(ctx, r.ID)
			if err != nil {
				return failure(err, "release")
			}
			out = append(out, releaseOf(r, vs))
		}
		pinned, err := functionsOf(ctx, q, ids...)
		if err != nil {
			return err
		}
		for i := range out {
			out[i].Functions = pinned[out[i].ID]
		}
		return nil
	})
	return out, err
}

// GetVersion returns one version of a plugin.
func (s *Service) GetVersion(ctx context.Context, p auth.Principal, pluginID string, version int64) (Version, error) {
	var out Version
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		plugin, err := s.pluginRow(ctx, q, p, pluginID)
		if err != nil {
			return err
		}
		v, err := q.GetVersion(ctx, dbgen.GetVersionParams{AppID: plugin.AppID, PluginID: plugin.ID, Version: version})
		if err != nil {
			return failure(err, "version")
		}
		out = versionOf(v)
		return nil
	})
	return out, err
}

// GetAppVersion returns a version of an app's bundle (plugin key ""), the
// app-level documents a release carries beside its plugins.
func (s *Service) GetAppVersion(ctx context.Context, p auth.Principal, appID string, version int64) (Version, error) {
	if err := authorize(p, auth.PluginRead, appID); err != nil {
		return Version{}, plxerr.New(plxerr.ResourceNotFound, "no such app bundle version")
	}
	app, err := parseID(appID, "app")
	if err != nil {
		return Version{}, err
	}
	var out Version
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		v, err := dbgen.New(tx).GetVersion(ctx, dbgen.GetVersionParams{AppID: app, PluginID: pgtype.UUID{}, Version: version})
		if err != nil {
			return failure(err, "app bundle version")
		}
		out = versionOf(v)
		return nil
	})
	return out, err
}

// ListVersions lists a plugin's versions, newest first; before is the
// version to continue before.
func (s *Service) ListVersions(ctx context.Context, p auth.Principal, pluginID, appID string, before int64, size int32) ([]Version, error) {
	if before <= 0 {
		before = 1 << 62
	}
	var out []Version
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		owner, err := s.versionsOwner(ctx, q, p, pluginID, appID)
		if err != nil {
			return err
		}
		rows, err := q.ListVersions(ctx, dbgen.ListVersionsParams{AppID: owner.AppID, PluginID: owner.ID, BeforeVersion: before, PageSize: size})
		if err != nil {
			return failure(err, "version")
		}
		for _, r := range rows {
			v := versionOf(r.PluginVersion)
			v.Released = r.Released
			out = append(out, v)
		}
		return nil
	})
	return out, err
}

// versionsOwner is whose versions a listing reads: the plugin pluginID, or
// with none, the app bundle of appID — the versions of no plugin (#197). Both
// are read with plugin.read on the app, as every version is.
func (s *Service) versionsOwner(ctx context.Context, q *dbgen.Queries, p auth.Principal, pluginID, appID string) (dbgen.Plugin, error) {
	if pluginID != "" || appID == "" {
		return s.pluginRow(ctx, q, p, pluginID)
	}
	app, err := parseID(appID, "app")
	if err != nil {
		return dbgen.Plugin{}, err
	}
	if err := authorize(p, auth.PluginRead, appID); err != nil {
		return dbgen.Plugin{}, plxerr.New(plxerr.ResourceNotFound, "no such app")
	}
	return dbgen.Plugin{AppID: app}, nil
}

// pluginRow reads a plugin the principal may read.
func (*Service) pluginRow(ctx context.Context, q *dbgen.Queries, p auth.Principal, pluginID string) (dbgen.Plugin, error) {
	id, err := parseID(pluginID, "plugin")
	if err != nil {
		return dbgen.Plugin{}, err
	}
	row, err := q.GetPluginIncludingDeleted(ctx, id)
	if err != nil {
		return dbgen.Plugin{}, failure(err, "plugin")
	}
	if err := authorize(p, auth.PluginRead, storage.ID(row.AppID)); err != nil {
		return dbgen.Plugin{}, plxerr.New(plxerr.ResourceNotFound, "no such plugin")
	}
	return row, nil
}

// PromoteRelease points a channel of an environment at a release. It
// copies no bytes and recompiles nothing (REL-004, REL-005); a release
// promoted to a production environment is kept for ever (REL-007). Every
// function version the release pins must have been promoted to the
// environment first (FN-006).
func (s *Service) PromoteRelease(ctx context.Context, p auth.Principal, appID string, sequence int64, envID, channelKey string, opts ...PromoteOption) (Release, error) {
	var o promoteOptions
	for _, opt := range opts {
		opt(&o)
	}
	if err := authorizeSomeEnvironment(p, auth.ReleasePromote, appID); err != nil {
		return Release{}, err
	}
	var out Release
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		_, env, err := s.environment(ctx, q, appID, envID)
		if err != nil {
			return err
		}
		if err := authorizeEnvironment(p, auth.ReleasePromote, appID, env.Key); err != nil {
			return err
		}
		row, vs, err := s.releaseRow(ctx, q, appID, sequence)
		if err != nil {
			return err
		}
		if err := requirePromoted(ctx, q, env, row.ID); err != nil {
			return err
		}
		if err := s.gatePromotion(ctx, appID, env, row, vs); err != nil {
			return err
		}
		// The server promotes only when it completes a rollout, whose creation
		// asked the approval engine about exactly this release and channel
		// (PrepareRollout); like its revert of a failing rollout (gateRollback)
		// it is not asked again.
		if p.Kind != auth.KindSystem {
			if err := s.requirePromotion(ctx, tx, p, appID, env, channelKey, row, vs, o.coveredBy); err != nil {
				return err
			}
		}
		if err := s.point(ctx, tx, p, env, channelKey, row); err != nil {
			return err
		}
		out = releaseOf(row, vs)
		return withFunctions(ctx, q, &out, row.ID)
	})
	return out, err
}

// PromoteOption changes how PromoteRelease decides a promotion.
type PromoteOption func(*promoteOptions)

type promoteOptions struct{ coveredBy string }

// CoveredBy has a promotion carried out by a release request count the
// request's approval (build log row 331): the request was approved for the
// builds, environment and channel the release is made of, so when its
// decisions satisfy every policy that matches the promotion the engine does
// not ask again. Any policy they do not satisfy is still asked.
func CoveredBy(approvalRequestID string) PromoteOption {
	return func(o *promoteOptions) { o.coveredBy = approvalRequestID }
}

// point sets a channel to a release. It is the last thing its transaction
// changes (place).
func (s *Service) point(ctx context.Context, tx pgx.Tx, p auth.Principal, env dbgen.Environment, channelKey string, row dbgen.Release) error {
	q := dbgen.New(tx)
	if channelKey == "" {
		channelKey = "production"
	}
	ch, err := q.GetChannelForUpdate(ctx, dbgen.GetChannelForUpdateParams{EnvironmentID: env.ID, Key: channelKey})
	if err != nil {
		return failure(err, "channel")
	}
	if _, err := q.PointChannel(ctx, dbgen.PointChannelParams{ID: ch.ID, ReleaseSequence: row.Sequence}); err != nil {
		return failure(err, "channel")
	}
	// The environment's timeline lists the release from now on, whatever the
	// channel points at later (build log row 322).
	if err := q.RecordChannelPromotion(ctx, dbgen.RecordChannelPromotionParams{
		OrganizationID: env.OrganizationID, AppID: env.AppID, EnvironmentID: env.ID, ChannelID: ch.ID, ReleaseID: row.ID,
	}); err != nil {
		return failure(err, "channel")
	}
	if err := s.enqueueManifest(ctx, tx, ch); err != nil {
		return err
	}
	if env.Production {
		if err := q.MarkReleaseProduction(ctx, row.ID); err != nil {
			return failure(err, "release")
		}
	}
	if err := s.record(ctx, tx, p, audit.Entry{
		Action: audit.ReleasePromoted, TargetKind: "release", TargetID: storage.ID(row.ID),
		Detail: fmt.Sprintf("sequence %d to %s/%s", row.Sequence, env.Key, channelKey),
	}); err != nil {
		return err
	}
	return s.place(ctx, q, env.OrganizationID, placement{release: row, env: env, delivered: true})
}

// RollbackRelease creates a release whose content equals an earlier one,
// with a higher sequence, and points the channel at it, so a device's
// anti-rollback rule never has to be relaxed (REL-006). A release the
// channel's standing forced rollback withdraws is refused, break-glass or
// not, since a new number would bring it back; the server's own revert of a
// rollout repeats the release the order names instead. Like a promotion it
// is a production change that approval policies and change freezes guard,
// except when the server reverts a failing rollout itself; with
// WithBreakGlass it is an emergency action instead (GOV-024).
func (s *Service) RollbackRelease(ctx context.Context, p auth.Principal, appID, envID, channelKey string, toSequence int64, notes string) (Release, error) {
	return s.RollbackReleaseWith(ctx, p, appID, envID, channelKey, toSequence, notes)
}

// RollbackReleaseWith is RollbackRelease with options, such as WithBreakGlass.
func (s *Service) RollbackReleaseWith(ctx context.Context, p auth.Principal, appID, envID, channelKey string, toSequence int64, notes string, opts ...ChangeOption) (Release, error) {
	if err := authorizeSomeEnvironment(p, auth.ReleasePromote, appID); err != nil {
		return Release{}, err
	}
	var (
		out   Release
		alert *breakglass.Record
	)
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		out, alert, err = s.rollbackTx(ctx, tx, p, appID, envID, channelKey, toSequence, notes, opts)
		return err
	})
	if err == nil {
		s.alert(ctx, alert)
	}
	return out, err
}

// rollbackTx checks a rollback, copies the earlier release into a new one
// and points the channel at it, in the transaction of the request. It
// returns the emergency record to alert on, if the rollback was one.
func (s *Service) rollbackTx(ctx context.Context, tx pgx.Tx, p auth.Principal, appID, envID, channelKey string, toSequence int64, notes string, opts []ChangeOption) (Release, *breakglass.Record, error) {
	q := dbgen.New(tx)
	app, env, err := s.environment(ctx, q, appID, envID)
	if err != nil {
		return Release{}, nil, err
	}
	if err := authorizeEnvironment(p, auth.ReleasePromote, appID, env.Key); err != nil {
		return Release{}, nil, err
	}
	earlier, vs, err := s.releaseRow(ctx, q, appID, toSequence)
	if err != nil {
		return Release{}, nil, err
	}
	if err := s.requireRollbackTarget(ctx, q, appID, env, earlier, vs); err != nil {
		return Release{}, nil, err
	}
	alert, err := s.gateRollback(ctx, tx, p, appID, env, channelKey, earlier, vs, opts)
	if err != nil {
		return Release{}, nil, err
	}
	if _, err := q.LockApp(ctx, app); err != nil {
		return Release{}, nil, failure(err, "app")
	}
	order, err := s.withdrawingOrder(ctx, q, env, channelKey, earlier)
	if err != nil {
		return Release{}, nil, err
	}
	if order != nil {
		if p.Kind != auth.KindSystem {
			return Release{}, nil, plxerr.New(plxerr.PreconditionFailed,
				"release %d is withdrawn by the forced rollback to release %d on channel %s; withdraw the forced rollback first, or roll back to release %d",
				toSequence, order.ReleaseSequence, channelOrDefault(channelKey), order.ReleaseSequence)
		}
		toSequence = int64(order.ReleaseSequence) //nolint:gosec // a sequence of this database
		if earlier, vs, err = s.releaseRow(ctx, q, appID, toSequence); err != nil {
			return Release{}, nil, err
		}
		if err := s.requireRollbackTarget(ctx, q, appID, env, earlier, vs); err != nil {
			return Release{}, nil, err
		}
		notes = fmt.Sprintf("Rollback to release %d, which the channel's forced rollback names", toSequence)
	}
	if notes == "" {
		notes = "Rollback to release " + strconv.FormatInt(toSequence, 10)
	}
	// A rollback reproduces the release, so it is as confidential as
	// the release it reproduces; it gets a content key of its own.
	out, err := s.insertRelease(ctx, tx, p, env, vs, toSequence, notes, earlier.Confidential)
	if err != nil {
		return Release{}, nil, err
	}
	row, err := q.GetRelease(ctx, dbgen.GetReleaseParams{AppID: app, Sequence: out.Sequence})
	if err != nil {
		return Release{}, nil, failure(err, "release")
	}
	if err := carryOver(ctx, q, &out, row.ID, earlier.ID); err != nil {
		return Release{}, nil, err
	}
	return out, alert, s.point(ctx, tx, p, env, channelKey, row)
}

// gateRollback decides whether a rollback may happen. An emergency rollback
// is recorded; the server's own revert of a failing rollout is never held;
// any other rollback is a promotion of the earlier release as far as
// approval policies and change freezes are concerned (GOV-020, GOV-025).
// It runs before the app is locked and before any audit entry
// (approval.Require).
func (s *Service) gateRollback(ctx context.Context, tx pgx.Tx, p auth.Principal, appID string, env dbgen.Environment, channelKey string, earlier dbgen.Release, vs []dbgen.PluginVersion, opts []ChangeOption) (*breakglass.Record, error) {
	if channelKey == "" {
		channelKey = defaultChannel
	}
	subject := fmt.Sprintf("rollback of %s/%s to release %d", env.Key, channelKey, earlier.Sequence)
	if em := emergencyOf(opts, breakglass.ActionRollback, subject, releaseHash(earlier, vs)); em != nil {
		return s.invoke(ctx, tx, p, appID, env, em)
	}
	if p.Kind == auth.KindSystem {
		return nil, nil
	}
	return nil, s.requirePromotion(ctx, tx, p, appID, env, channelKey, earlier, vs, "")
}

// requireRollbackTarget checks that the release is promoted in the
// environment and passes the promotion gates.
func (s *Service) requireRollbackTarget(ctx context.Context, q *dbgen.Queries, appID string, env dbgen.Environment, earlier dbgen.Release, vs []dbgen.PluginVersion) error {
	if err := requirePromoted(ctx, q, env, earlier.ID); err != nil {
		return err
	}
	return s.gatePromotion(ctx, appID, env, earlier, vs)
}

// carryOver gives a rollback release the functions and reports of the
// release it reproduces, and loads its functions into out.
func carryOver(ctx context.Context, q *dbgen.Queries, out *Release, to, from pgtype.UUID) error {
	if err := copyFunctions(ctx, q, to, from); err != nil {
		return err
	}
	if err := copyReports(ctx, q, to, from); err != nil {
		return err
	}
	return withFunctions(ctx, q, out, to)
}

// semverLess compares MAJOR.MINOR.PATCH versions; "" is lowest.
func semverLess(a, b string) bool {
	if a == b {
		return false
	}
	if a == "" {
		return true
	}
	pa, pb := strings.Split(a, "."), strings.Split(b, ".")
	for i := range min(len(pa), len(pb)) {
		x, _ := strconv.Atoi(pa[i])
		y, _ := strconv.Atoi(pb[i])
		if x != y {
			return x < y
		}
	}
	return len(pa) < len(pb)
}

// versionOf converts a stored version.
func versionOf(v dbgen.PluginVersion) Version {
	return Version{
		ID: storage.ID(v.ID), AppID: storage.ID(v.AppID), PluginID: storage.ID(v.PluginID), PluginKey: v.PluginKey,
		Version: v.Version, Label: v.Label, Notes: v.Notes, BundleSHA256: hex.EncodeToString(v.BundleSha256),
		BundleSize: v.BundleSize, RequiredFeatures: v.RequiredFeatures, MinRuntime: v.MinRuntime,
		Signature: v.Signature, KeyID: v.KeyID, Algorithm: v.Algorithm, SourceSnapshotID: storage.ID(v.SourceSnapshotID),
		PublishedBy: audit.Actor{Kind: v.PublishedByKind, ID: v.PublishedByID, Display: v.PublishedBy},
		CreatedAt:   storage.Time(v.CreatedAt),
	}
}

// releaseOf converts a stored release with its versions.
func releaseOf(r dbgen.Release, vs []dbgen.PluginVersion) Release {
	out := Release{
		ID: storage.ID(r.ID), AppID: storage.ID(r.AppID), EnvironmentID: storage.ID(r.EnvironmentID),
		Sequence: r.Sequence, AppVersionID: storage.ID(r.AppVersionID), RollbackOf: r.RollbackOf, Notes: r.Notes,
		MinRuntime: r.MinRuntime, RequiredFeatures: r.RequiredFeatures, Size: r.Size, Confidential: r.Confidential,
		CreatedBy: audit.Actor{Kind: r.CreatedByKind, ID: r.CreatedByID, Display: r.CreatedBy},
		CreatedAt: storage.Time(r.CreatedAt),
	}
	for _, v := range vs {
		if v.ID == r.AppVersionID {
			out.AppBundleSHA256, out.AppBundleSize = hex.EncodeToString(v.BundleSha256), v.BundleSize
			continue
		}
		out.VersionIDs = append(out.VersionIDs, storage.ID(v.ID))
	}
	return out
}
