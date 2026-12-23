// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/delta"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

// Precomputation defaults (REL-022): deltas from the newest RecentDeltas
// versions and from the PopularDeltas bundles most devices hold.
const (
	RecentDeltas  = 10
	PopularDeltas = 5
)

// DeltaMediaType is the media type of a stored delta.
const DeltaMediaType = "application/vnd.plux.delta"

// urlLifetime is how long a signed download URL stays valid.
const urlLifetime = 24 * time.Hour

// Sync actions (REL-032).
const (
	SyncKeep  = "keep"
	SyncDelta = "delta"
	SyncFull  = "full"
)

// DeltaJob asks the worker to precompute the deltas to a new bundle.
type DeltaJob struct {
	OrganizationID string `json:"organizationId"`
	AppID          string `json:"appId"`
	PluginKey      string `json:"pluginKey"`
	ToSHA256       string `json:"toSha256"`
}

// Kind names the job.
func (DeltaJob) Kind() string { return "delta.precompute" }

// ManifestRequest is what a device sends (REL-032). The organisation,
// app and environment come from its credential, not from the request.
type ManifestRequest struct {
	OrganizationID, AppID, EnvironmentID, Channel string
	// DeviceID is the requesting device, whose key-agreement key a
	// confidential release's content key is wrapped to (SEC-053).
	DeviceID string
	// HostBuild is the build the device registered or last reported; a
	// build that cannot run the channel's release gets the manifest of
	// the newest release it can (REL-080).
	HostBuild         string
	InstalledSequence int64
	// Installed maps a plugin key, or "" for the app bundle, to the hash
	// of the bundle the device holds.
	Installed   map[string][]byte
	IfNoneMatch string
	// InstalledDigest stands for Installed on an up-to-date check
	// (NFR-006): InstalledDigest of the bundles the device holds.
	InstalledDigest []byte
	// ConfigVersion is the version of the security configuration the
	// device holds, 0 for the built-in defaults (SEC-182).
	ConfigVersion int64
	// Targeting is what the device reports about itself for rollouts
	// (REL-051).
	Targeting Targeting
}

// SyncStep tells a device how to obtain one bundle.
type SyncStep struct {
	Action string
	// From is the installed bundle a delta applies to.
	From string
	URL  string
	Size int64
}

// ServedManifest is a manifest with the plan for one device.
type ServedManifest struct {
	NotModified bool
	// NoRelease says the channel exists and nothing has been published to
	// it yet (SYN-016); every other field is unset.
	NoRelease bool
	// InstalledRequired asks a device that sent only InstalledDigest for
	// its installed bundles: the manifest changed, and its plan needs them.
	InstalledRequired bool
	ETag              string
	// Signed is the canonical JSON the signatures cover.
	Signed []byte
	// Metadata names the update-metadata versions current for the
	// environment: where the device fetches the timestamp and snapshot
	// that vouch for this manifest (SEC-050). Zero before its root.
	Metadata   MetadataRef
	Document   SignedManifest
	Signatures []ManifestSignature
	// Plan holds a step per plugin key, and "" for the app bundle.
	Plan map[string]SyncStep
	// URLs holds the full bundle's location per key.
	URLs map[string]string
	// ConfigPatch is the RFC 7396 merge patch, as JSON, that brings the
	// device's security configuration to the version the manifest pins; it
	// is empty when the device holds that version (SEC-182).
	ConfigPatch []byte
	// ConfigFullRequired is set when ConfigPatch is not a patch from the
	// device's version but from nothing, or when there is none.
	ConfigFullRequired bool
	// ContentKey is the key of a confidential release, wrapped for the
	// requesting device; nil when no bundle of the manifest is
	// confidential (SEC-053). It is outside the signed part.
	ContentKey *bundle.WrappedKey
}

// GetManifest returns the newest signed manifest of a channel with the
// sync plan for the device's installed bundles (REL-030–REL-033). The
// same manifest and installed bundles always give the same answer. The
// ETag names the manifest; a device that sends it back and holds exactly
// the manifest's bundles gets "not modified" — one small response
// (REL-031). A device that sends it without holding them (a download
// failed after the manifest was accepted) gets the manifest and its plan
// again. A device may send InstalledDigest in place of its bundles
// (NFR-006): it matches when the device holds exactly the manifest's
// bundles, and otherwise the device is asked for them (InstalledRequired),
// since the plan's deltas depend on them. A device whose security
// configuration is not the one the manifest pins is not answered "not
// modified" and receives the patch to it (SEC-182).
func (s *Service) GetManifest(ctx context.Context, r ManifestRequest) (ServedManifest, error) {
	if r.Channel == tenancy.AuditChannelKey {
		return ServedManifest{}, plxerr.New(plxerr.PermissionDenied, "the %s channel holds reconstruction releases and is never served to a device (SEC-142)", tenancy.AuditChannelKey)
	}
	base, err := s.manifestFor(ctx, r)
	if err != nil {
		return ServedManifest{}, err
	}
	if base.none {
		return ServedManifest{NoRelease: true}, nil
	}
	out := ServedManifest{Document: base.doc, Signatures: base.signatures, Signed: base.signed, Metadata: base.metadata}
	targets := map[string]SignedBundle{"": out.Document.AppBundle}
	for _, p := range out.Document.Plugins {
		targets[p.Key] = p.SignedBundle
	}
	// The manifest pins its configuration, so its identity, and with it
	// the ETag, covers the configuration version.
	out.ETag = etag(base.id[:])
	pinned := int64(0)
	if base.doc.Config != nil {
		pinned = base.doc.Config.Version
	}
	if r.IfNoneMatch != "" && r.IfNoneMatch == out.ETag && r.ConfigVersion == pinned &&
		(holds(targets, r.Installed) || digestHolds(targets, r.InstalledDigest)) {
		return ServedManifest{NotModified: true, ETag: out.ETag}, nil
	}
	if len(r.Installed) == 0 && len(r.InstalledDigest) > 0 {
		return ServedManifest{InstalledRequired: true, ETag: out.ETag}, nil
	}
	out.Plan = make(map[string]SyncStep, len(targets))
	out.URLs = make(map[string]string, len(targets))
	for _, key := range slices.Sorted(mapsKeys(targets)) {
		step, full, err := s.plan(ctx, r.OrganizationID, targets[key], r.Installed[key])
		if err != nil {
			return ServedManifest{}, err
		}
		out.Plan[key], out.URLs[key] = step, full
	}
	if err := s.deliverConfig(ctx, r, pinned, &out); err != nil {
		return ServedManifest{}, err
	}
	if slices.ContainsFunc(slices.Collect(maps.Values(targets)), isConfidential) {
		if out.ContentKey, err = s.contentKey(ctx, r, out.Document); err != nil {
			return ServedManifest{}, err
		}
	}
	return out, nil
}

// deliverConfig adds the configuration patch for a device that holds
// another version than the manifest pins.
func (s *Service) deliverConfig(ctx context.Context, r ManifestRequest, pinned int64, out *ServedManifest) error {
	if s.o.SecurityConfig == nil {
		return nil
	}
	d, err := s.o.SecurityConfig.Deliver(ctx, seccfg.Scope{
		OrganizationID: r.OrganizationID, AppID: r.AppID, EnvironmentID: r.EnvironmentID,
	}, r.ConfigVersion, pinned)
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	out.ConfigPatch, out.ConfigFullRequired = d.Patch, d.FullRequired
	return nil
}

// manifestTTL is how long a replica reuses a channel's newest manifest
// before reading it again: far inside the minute a rollback may take to
// reach online devices (REL-006), and what lets a replica answer
// thousands of unchanged devices a second (NFR-020).
const manifestTTL = time.Second

// cachedManifest is a channel's newest manifest, parsed once.
type cachedManifest struct {
	id         [16]byte
	doc        SignedManifest
	signatures []ManifestSignature
	signed     []byte
	metadata   MetadataRef
	// incompatible is set on a rollout's manifest, see manifestRead.
	incompatible map[string]bool
	// none marks a channel nothing has been published to yet: cached like
	// a manifest, so devices that start before the first publish do not
	// each read the database (SYN-016).
	none  bool
	until time.Time
}

// manifestCache holds each channel's newest manifest for manifestTTL.
type manifestCache struct {
	mu      sync.Mutex
	entries map[string]cachedManifest
}

// clear forgets every cached manifest.
func (c *manifestCache) clear() {
	c.mu.Lock()
	c.entries = nil
	c.mu.Unlock()
}

// maxCachedManifests bounds the cache; past it, the cache starts over.
const maxCachedManifests = 10000

// latestManifest returns a channel's newest manifest, from the cache when
// it is fresh.
func (s *Service) latestManifest(ctx context.Context, org, env, channel, build string) (cachedManifest, error) {
	return s.cachedManifest(ctx, org, org+"/"+env+"/"+channel+"/"+build, func(ctx context.Context, q *dbgen.Queries) (manifestRead, error) {
		ch, err := q.GetChannel(ctx, dbgen.GetChannelParams{EnvironmentID: storage.MustUUID(env), Key: channel})
		if err != nil {
			return manifestRead{}, failure(err, "channel")
		}
		var row dbgen.Manifest
		if build == "" {
			row, err = q.LatestManifest(ctx, ch.ID)
		} else {
			row, err = q.LatestManifestForBuild(ctx, dbgen.LatestManifestForBuildParams{ChannelID: ch.ID, HostBuild: build})
		}
		if errors.Is(err, pgx.ErrNoRows) && build != "" {
			// Releases for other host builds only: still "no such manifest", so a
			// device on a build no release supports is not told it is up to date.
			if _, latest := q.LatestManifest(ctx, ch.ID); !errors.Is(latest, pgx.ErrNoRows) {
				return manifestRead{}, failure(err, "manifest")
			}
		}
		if errors.Is(err, pgx.ErrNoRows) {
			return manifestRead{none: true}, nil
		}
		if err != nil {
			return manifestRead{}, failure(err, "manifest")
		}
		ref, err := metadataRef(ctx, q, ch.EnvironmentID)
		return manifestRead{row: row, ref: ref}, err
	})
}

// manifestRead is what reading a manifest from the database yields.
type manifestRead struct {
	row dbgen.Manifest
	ref MetadataRef
	// incompatible holds the host builds that cannot run the manifest's
	// release; only a rollout's manifest has them, since the channel's own
	// has a fallback manifest per such build (REL-080).
	incompatible map[string]bool
	// none: the channel exists and holds no manifest yet.
	none bool
}

// metadataRef names the update-metadata versions current for an environment.
func metadataRef(ctx context.Context, q *dbgen.Queries, environment pgtype.UUID) (MetadataRef, error) {
	v, err := q.LatestMetadataVersions(ctx, environment)
	if err != nil {
		return MetadataRef{}, failure(err, "metadata")
	}
	return MetadataRef{Root: v.RootVersion, Snapshot: v.SnapshotVersion, Timestamp: v.TimestampVersion}, nil
}

// cachedManifest returns the manifest read names, from the cache when it is
// fresh under key.
func (s *Service) cachedManifest(ctx context.Context, org, key string, read func(context.Context, *dbgen.Queries) (manifestRead, error)) (cachedManifest, error) {
	now := s.now()
	s.manifests.mu.Lock()
	c, ok := s.manifests.entries[key]
	s.manifests.mu.Unlock()
	if ok && now.Before(c.until) {
		return c, nil
	}
	var got manifestRead
	err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		got, err = read(ctx, dbgen.New(tx))
		return err
	})
	if err != nil {
		return cachedManifest{}, fmt.Errorf("release: %w", err)
	}
	if got.none {
		c = cachedManifest{none: true, until: now.Add(manifestTTL)}
		s.storeManifest(key, c)
		return c, nil
	}
	c = cachedManifest{id: got.row.ID.Bytes, signed: got.row.Signed, metadata: got.ref, incompatible: got.incompatible, until: now.Add(manifestTTL)}
	if err := json.Unmarshal(got.row.Signed, &c.doc); err != nil {
		return cachedManifest{}, fmt.Errorf("release: a stored manifest: %w", err)
	}
	if err := json.Unmarshal(got.row.Signatures, &c.signatures); err != nil {
		return cachedManifest{}, fmt.Errorf("release: a stored manifest: %w", err)
	}
	s.storeManifest(key, c)
	return c, nil
}

// plan chooses how a device gets from what it holds to the target
// bundle: keep it, apply a delta, or download the bundle (REL-023).
func (s *Service) plan(ctx context.Context, org string, target SignedBundle, installed []byte) (SyncStep, string, error) {
	to, ok := parseHashRef(target.Hash)
	if !ok {
		return SyncStep{}, "", fmt.Errorf("release: a stored manifest names %q", target.Hash)
	}
	full, err := s.objectURL(ctx, objects.KindBundle, to)
	if err != nil {
		return SyncStep{}, "", err
	}
	if bytes.Equal(installed, to) {
		return SyncStep{Action: SyncKeep}, full, nil
	}
	fullStep := SyncStep{Action: SyncFull, URL: full, Size: target.Size}
	// Ciphertext does not diff: a confidential bundle downloads whole,
	// whatever the device holds (SEC-053, ADR-0055).
	if len(installed) != sha256.Size || isConfidential(target) {
		return fullStep, full, nil
	}
	d, found, err := s.Delta(ctx, org, installed, to)
	if err != nil || !found || !delta.Worthwhile(d.Size, d.FullSize) {
		return fullStep, full, err
	}
	u, err := s.objectURL(ctx, objects.KindDelta, d.DeltaSha256)
	if err != nil {
		return SyncStep{}, "", err
	}
	return SyncStep{Action: SyncDelta, From: hashRef(installed), URL: u, Size: d.Size}, full, nil
}

// etag identifies a manifest. It does not depend on what the device
// holds: the response a device syncs from was computed for the bundles it
// held before, and its ETag must still match once the device holds the
// new ones.
func etag(manifestID []byte) string {
	h := sha256.Sum256(manifestID)
	return `"` + hex.EncodeToString(h[:16]) + `"`
}

// holds reports whether installed is exactly the bundles of targets.
func holds(targets map[string]SignedBundle, installed map[string][]byte) bool {
	if len(installed) != len(targets) {
		return false
	}
	for k, t := range targets {
		want, ok := parseHashRef(t.Hash)
		if !ok || !bytes.Equal(installed[k], want) {
			return false
		}
	}
	return true
}

// InstalledDigest is what a device holding installed sends in place of it
// (NFR-006, ADR-0037): the SHA-256 of one line "<key>:<sha256 hex>\n" per
// bundle, sorted by key, the app bundle's key empty.
func InstalledDigest(installed map[string][]byte) []byte {
	h := sha256.New()
	for _, k := range slices.Sorted(mapsKeys(installed)) {
		_, _ = fmt.Fprintf(h, "%s:%x\n", k, installed[k])
	}
	return h.Sum(nil)
}

// digestHolds reports whether digest is that of exactly the targets.
func digestHolds(targets map[string]SignedBundle, digest []byte) bool {
	if len(digest) == 0 {
		return false
	}
	want := make(map[string][]byte, len(targets))
	for k, t := range targets {
		h, ok := parseHashRef(t.Hash)
		if !ok {
			return false
		}
		want[k] = h
	}
	return bytes.Equal(InstalledDigest(want), digest)
}

func mapsKeys[V any](m map[string]V) func(func(string) bool) {
	return func(yield func(string) bool) {
		for k := range m {
			if !yield(k) {
				return
			}
		}
	}
}

// ObjectURL is where a client downloads a stored object of the given kind
// and hash (DEP-041).
func (s *Service) ObjectURL(ctx context.Context, kind objects.Kind, sum []byte) (string, error) {
	return s.objectURL(ctx, kind, sum)
}

// objectURL is where a device downloads an object: the store's own
// location when it has one (a CDN or a signed URL), else this server's
// object endpoint (DEP-041).
func (s *Service) objectURL(ctx context.Context, kind objects.Kind, sum []byte) (string, error) {
	key, err := objects.Key(kind, hex.EncodeToString(sum))
	if err != nil {
		return "", fmt.Errorf("release: %w", err)
	}
	u, err := s.o.Objects.URL(ctx, key, urlLifetime)
	if err != nil {
		return "", fmt.Errorf("release: %w", err)
	}
	if u == "" {
		u = strings.TrimSuffix(s.o.PublicBaseURL, "/") + ObjectsPath + key
	}
	return u, nil
}

// ObjectsPath is where the server serves content-addressed objects
// itself when no CDN is configured.
const ObjectsPath = "/v1/objects/"

// Delta returns the delta between two bundles of an organisation,
// computing and storing it on first request. Concurrent requests for
// the same pair compute it once (REL-022); found is false when the old
// bundle is not one this organisation published.
func (s *Service) Delta(ctx context.Context, org string, from, to []byte) (dbgen.Delta, bool, error) {
	var row dbgen.Delta
	err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		row, err = dbgen.New(tx).GetDelta(ctx, dbgen.GetDeltaParams{FromSha256: from, ToSha256: to})
		return err //nolint:wrapcheck // translated below
	})
	if err == nil {
		return row, true, nil
	}
	if !errors.Is(err, pgx.ErrNoRows) {
		return dbgen.Delta{}, false, fmt.Errorf("release: %w", err)
	}
	key := org + "/" + hex.EncodeToString(from) + "/" + hex.EncodeToString(to)
	return s.flights.do(key, func() (dbgen.Delta, bool, error) { return s.computeDelta(ctx, org, from, to) })
}

// computeDelta builds, stores and records one delta.
func (s *Service) computeDelta(ctx context.Context, org string, from, to []byte) (dbgen.Delta, bool, error) {
	var owned bool
	err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		n, err := dbgen.New(tx).CountVersionsWithBundle(ctx, from)
		owned = n > 0
		return err //nolint:wrapcheck // one statement
	})
	if err != nil {
		return dbgen.Delta{}, false, fmt.Errorf("release: %w", err)
	}
	if !owned {
		return dbgen.Delta{}, false, nil
	}
	oldBytes, err := s.load(ctx, from)
	if err != nil {
		return dbgen.Delta{}, false, err
	}
	newBytes, err := s.load(ctx, to)
	if err != nil {
		return dbgen.Delta{}, false, err
	}
	d, err := delta.Diff(oldBytes, newBytes)
	if err != nil {
		return dbgen.Delta{}, false, fmt.Errorf("release: %w", err)
	}
	compressed, err := bundle.Compress(newBytes)
	if err != nil {
		return dbgen.Delta{}, false, fmt.Errorf("release: %w", err)
	}
	sum := sha256.Sum256(d)
	if err := s.store(ctx, objects.KindDelta, sum[:], d, DeltaMediaType); err != nil {
		return dbgen.Delta{}, false, err
	}
	row := dbgen.Delta{
		OrganizationID: storage.MustUUID(org), FromSha256: from, ToSha256: to, DeltaSha256: sum[:],
		Size: int64(len(d)), FullSize: int64(len(compressed)),
	}
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if err := q.InsertDelta(ctx, dbgen.InsertDeltaParams{
			OrganizationID: row.OrganizationID, FromSha256: from, ToSha256: to, DeltaSha256: row.DeltaSha256,
			Size: row.Size, FullSize: row.FullSize,
		}); err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		// Whoever may have the new bundle may have the delta to it.
		if err := q.LockObjectAccess(ctx, row.OrganizationID); err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		return q.PublishDelta(ctx, dbgen.PublishDeltaParams{OrganizationID: row.OrganizationID, DeltaSha256: row.DeltaSha256, ToSha256: to}) //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return dbgen.Delta{}, false, fmt.Errorf("release: %w", err)
	}
	return row, true, nil
}

// load reads a stored bundle.
func (s *Service) load(ctx context.Context, sum []byte) ([]byte, error) {
	key, err := objects.Key(objects.KindBundle, hex.EncodeToString(sum))
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	data, _, err := s.o.Objects.Get(ctx, key)
	if err != nil {
		return nil, fmt.Errorf("release: read bundle: %w", err)
	}
	return data, nil
}

// PrecomputeDeltas computes the deltas to a newly published bundle from
// the plugin's newest versions and from the bundles most devices hold
// (REL-022). The worker runs it after a publish.
func (s *Service) PrecomputeDeltas(ctx context.Context, job DeltaJob) error {
	to, err := hex.DecodeString(job.ToSHA256)
	if err != nil || len(to) != sha256.Size {
		return fmt.Errorf("release: a delta job names %q", job.ToSHA256)
	}
	var froms [][]byte
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: job.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		app := storage.MustUUID(job.AppID)
		recent, err := q.RecentVersionBundles(ctx, dbgen.RecentVersionBundlesParams{AppID: app, PluginKey: job.PluginKey, N: RecentDeltas + 1})
		if err != nil {
			return err //nolint:wrapcheck // translated below
		}
		popular, err := q.PopularBundles(ctx, dbgen.PopularBundlesParams{AppID: app, PluginKey: job.PluginKey, N: PopularDeltas})
		if err != nil {
			return err //nolint:wrapcheck // translated below
		}
		froms = recent
		for _, p := range popular {
			froms = append(froms, p.BundleSha256)
		}
		return nil
	})
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	seen := map[string]bool{string(to): true}
	var errs []error
	for _, from := range froms {
		if seen[string(from)] {
			continue
		}
		seen[string(from)] = true
		_, _, err := s.Delta(ctx, job.OrganizationID, from, to)
		errs = append(errs, err)
	}
	return errors.Join(errs...)
}

// firstKey records and returns the public half of an environment's manifest key before anything was signed with it,
// as the first publish would (SignDocument): a host project generated for a new app embeds it, so the project builds
// and verifies the app's first release without waiting for one. Nothing is signed. A role without a signer, and a
// production environment on a backend that may not sign for production (SEC-056), record nothing: their key appears
// with their first release.
func (s *Service) firstKey(ctx context.Context, q *dbgen.Queries, env dbgen.Environment) ([]RootKey, error) {
	if s.o.Signer == nil || (env.Production && !s.o.ProductionSigning) || env.SigningKeyRef == "" {
		return nil, nil
	}
	pub, keyID, err := s.o.Signer.PublicKey(ctx, env.SigningKeyRef)
	if err != nil {
		return nil, fmt.Errorf("release: the manifest key: %w", err)
	}
	key := RootKey{
		KeyID: keyID, Algorithm: signing.Algorithm, Role: updatemeta.RoleTargets, PublicKey: pub,
		EnvironmentType: environmentType(env),
	}
	if err := q.UpsertEnvironmentKey(ctx, dbgen.UpsertEnvironmentKeyParams{
		EnvironmentID: env.ID, OrganizationID: env.OrganizationID, KeyID: key.KeyID, Algorithm: key.Algorithm,
		PublicKey: key.PublicKey, Role: key.Role, EnvironmentType: key.EnvironmentType,
	}); err != nil {
		return nil, failure(err, "environment key")
	}
	return []RootKey{key}, nil
}

// RootKey is a public key devices verify manifests and bundles with.
type RootKey struct {
	KeyID, Algorithm, Role string
	PublicKey              []byte
	// EnvironmentType is "production" or "development" (SEC-056).
	EnvironmentType string
}

// RootKeys returns the keys an environment has signed with and, when an
// operator has uploaded a root, the keys that root lists for each role
// (SEC-051). They are public; a host project embeds them (CLI-004).
func (s *Service) RootKeys(ctx context.Context, org, envID string) ([]RootKey, error) {
	var out []RootKey
	err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		env, err := q.GetEnvironment(ctx, storage.MustUUID(envID))
		if err != nil {
			return failure(err, "environment")
		}
		rows, err := q.ListEnvironmentKeys(ctx, env.ID)
		if err != nil {
			return fmt.Errorf("release: %w", err)
		}
		for _, r := range rows {
			out = append(out, RootKey{KeyID: r.KeyID, Algorithm: r.Algorithm, Role: r.Role, PublicKey: r.PublicKey, EnvironmentType: r.EnvironmentType})
		}
		if len(rows) == 0 {
			first, err := s.firstKey(ctx, q, env)
			if err != nil {
				return err
			}
			out = append(out, first...)
		}
		listed, err := rootKeys(ctx, q, env)
		if err != nil {
			return err
		}
		out = append(out, listed...)
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	return out, nil
}

// enqueueDeltas asks the worker to precompute the deltas to a version.
func (s *Service) enqueueDeltas(ctx context.Context, tx pgx.Tx, org, app, pluginKey string, to []byte) error {
	if s.o.Jobs == nil {
		return nil
	}
	if err := s.o.Jobs.Enqueue(ctx, tx, DeltaJob{OrganizationID: org, AppID: app, PluginKey: pluginKey, ToSHA256: hex.EncodeToString(to)}); err != nil {
		return fmt.Errorf("release: %w", err)
	}
	return nil
}

// flightGroup runs one computation per key at a time; later callers for
// the same key wait for the first one's result.
type flightGroup struct {
	mu    sync.Mutex
	calls map[string]*flight
}

type flight struct {
	done  chan struct{}
	row   dbgen.Delta
	found bool
	err   error
}

func (g *flightGroup) do(key string, f func() (dbgen.Delta, bool, error)) (dbgen.Delta, bool, error) {
	g.mu.Lock()
	if c, ok := g.calls[key]; ok {
		g.mu.Unlock()
		<-c.done
		return c.row, c.found, c.err
	}
	c := &flight{done: make(chan struct{})}
	if g.calls == nil {
		g.calls = map[string]*flight{}
	}
	g.calls[key] = c
	g.mu.Unlock()
	c.row, c.found, c.err = f()
	g.mu.Lock()
	delete(g.calls, key)
	g.mu.Unlock()
	close(c.done)
	return c.row, c.found, c.err
}

// storeManifest keeps a channel's newest manifest, or its absence, for
// manifestTTL.
func (s *Service) storeManifest(key string, c cachedManifest) {
	s.manifests.mu.Lock()
	defer s.manifests.mu.Unlock()
	if s.manifests.entries == nil || len(s.manifests.entries) >= maxCachedManifests {
		s.manifests.entries = map[string]cachedManifest{}
	}
	s.manifests.entries[key] = c
}
