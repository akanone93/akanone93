// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"bytes"
	"context"
	"encoding/hex"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
)

// Who may download a stored object (ADR-0117, DEP-041, AST-001, SEC-053).
// An object is named by the hash of its bytes, which is no permission:
//
//   - anyone may have what a release sealed in no environment names, and the
//     sealed copies of a confidential one, which are ciphertext;
//   - a device may also have what a release delivered in its own environment
//     names; of one delivered sealed there only the asset files, and only
//     when it would be given the release's content key;
//   - a person may also have what the apps they may read hold.
//
// Which version names which files, and where a release goes, is written in
// the transaction that publishes, releases, promotes, signs or changes the
// setting, so every replica answers from the same rows. RecordObjectAccess
// writes it for what was stored before; until it has, nothing is refused.

// placement is one environment a release was made in or delivered to.
type placement struct {
	release   dbgen.Release
	env       dbgen.Environment
	delivered bool
}

// placements are the placements of releases delivered in one environment.
func placements(env dbgen.Environment, releases []dbgen.Release) []placement {
	out := make([]placement, len(releases))
	for i, r := range releases {
		out[i] = placement{release: r, env: env, delivered: true}
	}
	return out
}

// place notes where releases of an organisation go and settles which of
// their objects are public. It takes a lock that every such change waits
// for, so a transaction calls it last, once it holds all its other locks;
// the setting that seals a release is read under it.
func (s *Service) place(ctx context.Context, q *dbgen.Queries, org pgtype.UUID, places ...placement) error {
	if len(places) == 0 {
		return nil
	}
	if err := q.LockObjectAccess(ctx, org); err != nil {
		return failure(err, "object access")
	}
	releases := make([]pgtype.UUID, len(places))
	changed := false
	for i, p := range places {
		sealed, err := s.deliveredSealed(ctx, q, p.env, p.release)
		if err != nil {
			return err
		}
		n, err := q.RecordReleaseEnvironment(ctx, dbgen.RecordReleaseEnvironmentParams{
			ReleaseID: p.release.ID, EnvironmentID: p.env.ID, OrganizationID: org, Delivered: p.delivered, Sealed: sealed,
		})
		if err != nil {
			return failure(err, "object access")
		}
		releases[i] = p.release.ID
		changed = changed || n > 0
	}
	if !changed {
		return publishSealed(ctx, q, org, releases)
	}
	return settle(ctx, q, org, releases)
}

// settle makes the public table agree with where releases go: those
// named, or with nil every release of the organisation. The caller holds
// the lock of LockObjectAccess.
func settle(ctx context.Context, q *dbgen.Queries, org pgtype.UUID, releases []pgtype.UUID) error {
	if releases != nil && len(releases) == 0 {
		return nil
	}
	if _, err := q.WithdrawVersions(ctx, dbgen.WithdrawVersionsParams{OrganizationID: org, Releases: releases}); err != nil {
		return failure(err, "object access")
	}
	grants, err := q.GrantVersions(ctx, dbgen.GrantVersionsParams{OrganizationID: org, Releases: releases})
	if err != nil {
		return failure(err, "object access")
	}
	if len(grants) > 0 {
		if err := q.PublishGrantedVersions(ctx, grants); err != nil {
			return failure(err, "object access")
		}
	}
	return publishSealed(ctx, q, org, releases)
}

// publishSealed lists the sealed copies of confidential releases as public.
func publishSealed(ctx context.Context, q *dbgen.Queries, org pgtype.UUID, releases []pgtype.UUID) error {
	if err := q.GrantSealedBundles(ctx, dbgen.GrantSealedBundlesParams{OrganizationID: org, Releases: releases}); err != nil {
		return failure(err, "object access")
	}
	if err := q.PublishSealedBundles(ctx, dbgen.PublishSealedBundlesParams{OrganizationID: org, Releases: releases}); err != nil {
		return failure(err, "object access")
	}
	return nil
}

// resealEnvironment applies a changed confidentialBundles setting to the
// releases of an environment, in the transaction of the change: what is
// sealed from now on leaves the public table with it.
func (s *Service) resealEnvironment(ctx context.Context, q *dbgen.Queries, org, env pgtype.UUID) error {
	if err := q.LockObjectAccess(ctx, org); err != nil {
		return failure(err, "object access")
	}
	setting, err := s.confidentialSetting(ctx, q, env)
	if err != nil {
		return err
	}
	releases, err := q.SetEnvironmentSealing(ctx, dbgen.SetEnvironmentSealingParams{
		EnvironmentID: env, Required: setting == "required", Optional: setting == "optional",
	})
	if err != nil {
		return failure(err, "object access")
	}
	if len(releases) == 0 {
		return nil
	}
	return settle(ctx, q, org, releases)
}

// recordAssets records the files a version's bundle names.
func (s *Service) recordAssets(ctx context.Context, q *dbgen.Queries, version pgtype.UUID, data []byte) error {
	files, err := s.assetsOf(data)
	if err != nil {
		return err
	}
	return recordFiles(ctx, q, version, files)
}

func recordFiles(ctx context.Context, q *dbgen.Queries, version pgtype.UUID, files [][]byte) error {
	if len(files) > 0 {
		if err := q.RecordVersionAssets(ctx, dbgen.RecordVersionAssetsParams{PluginVersionID: version, Files: files}); err != nil {
			return failure(err, "version")
		}
	}
	if err := q.MarkVersionAssetsRecorded(ctx, version); err != nil {
		return failure(err, "version")
	}
	return nil
}

// assetsOf lists the hashes a bundle's asset index names.
func (s *Service) assetsOf(data []byte) ([][]byte, error) {
	b, err := bundle.ReadStructure(data)
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	sums, err := b.AssetHashes(s.o.Limits)
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	out := make([][]byte, len(sums))
	for i := range sums {
		out[i] = sums[i][:]
	}
	return out, nil
}

// errUnreadable marks a stored bundle that is gone or damaged: reading it
// again gives nothing else.
var errUnreadable = errors.New("release: the stored bundle cannot be read")

// storedAssets lists the files a stored version's bundle names. A failure
// that is not errUnreadable is the store's and may pass.
func (s *Service) storedAssets(ctx context.Context, v dbgen.PluginVersion) ([][]byte, error) {
	data, err := s.load(ctx, v.BundleSha256)
	if errors.Is(err, objects.ErrNotFound) {
		return nil, fmt.Errorf("%w: %w", errUnreadable, err)
	}
	if err != nil {
		return nil, err
	}
	if sum, err := bundle.HashOf(data); err != nil || !bytes.Equal(sum[:], v.BundleSha256) {
		return nil, fmt.Errorf("%w: its bytes do not match its hash", errUnreadable)
	}
	files, err := s.assetsOf(data)
	if err != nil {
		return nil, fmt.Errorf("%w: %w", errUnreadable, err)
	}
	return files, nil
}

// recordMissing records the files of the releases' versions that a server
// without these tables published, so that a release signed during a rolling
// upgrade is complete, and reports whether there were any. What cannot be
// read is left to RecordObjectAccess, which reports it.
func (s *Service) recordMissing(ctx context.Context, q *dbgen.Queries, releases []pgtype.UUID) (bool, error) {
	versions, err := q.ListUnrecordedVersionsOfReleases(ctx, releases)
	if err != nil {
		return false, failure(err, "version")
	}
	recorded := false
	for _, v := range versions {
		files, err := s.storedAssets(ctx, v)
		if errors.Is(err, errUnreadable) {
			continue
		}
		if err != nil {
			return false, err
		}
		if err := recordFiles(ctx, q, v.ID, files); err != nil {
			return false, err
		}
		recorded = true
	}
	return recorded, nil
}

// placeSigned notes that releases were signed for an environment. It is the
// last step of a signing transaction (place).
func (s *Service) placeSigned(ctx context.Context, q *dbgen.Queries, env dbgen.Environment, releases []dbgen.Release) error {
	ids := make([]pgtype.UUID, len(releases))
	for i, r := range releases {
		ids[i] = r.ID
	}
	recorded, err := s.recordMissing(ctx, q, ids)
	if err != nil {
		return err
	}
	if err := s.place(ctx, q, env.OrganizationID, placements(env, releases)...); err != nil || !recorded {
		return err
	}
	return settle(ctx, q, env.OrganizationID, ids) // a version becomes public only once it is recorded
}

// PublicObject reports whether anyone may download an object. It is true
// of every object until an installation upgraded with releases of its own
// has recorded what they name (ObjectAccessEnforced).
func (s *Service) PublicObject(ctx context.Context, kind objects.Kind, sum []byte) (bool, error) {
	enforced, err := s.ObjectAccessEnforced(ctx)
	if err != nil {
		return false, err
	}
	if !enforced {
		return true, nil
	}
	public, err := dbgen.New(s.o.DB.Pool()).IsPublicObject(ctx, dbgen.IsPublicObjectParams{Kind: string(kind), Sha256: sum})
	if err != nil {
		return false, fmt.Errorf("release: object access: %w", err)
	}
	return public, nil
}

// ObjectAccessEnforced reports whether downloads are refused to those who
// may not have them. It never becomes false again, so a process that has
// read it once asks no more; one that cannot read it serves nothing.
func (s *Service) ObjectAccessEnforced(ctx context.Context) (bool, error) {
	if s.accessEnforced.Load() {
		return true, nil
	}
	enforced, err := dbgen.New(s.o.DB.Pool()).ObjectAccessEnforced(ctx)
	if err != nil {
		return false, fmt.Errorf("release: object access: %w", err)
	}
	if enforced {
		s.accessEnforced.Store(true)
	}
	return enforced, nil
}

// DeviceObject reports whether a device may download an object because a
// release delivered in its environment names it. Of a release delivered
// sealed there only the asset files are given, to a device that would be
// given its content key (SEC-053): the plain bundle and its deltas are what
// the sealing keeps back.
func (s *Service) DeviceObject(ctx context.Context, d device.Identity, kind objects.Kind, sum []byte) (bool, error) {
	env, err := parseID(d.EnvironmentID, "environment")
	if err != nil {
		return false, err
	}
	org, err := parseID(d.OrganizationID, "organisation")
	if err != nil {
		return false, err
	}
	var plain, sealed bool
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: d.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		var err error
		switch kind {
		case objects.KindAsset:
			var row dbgen.DeviceAssetDeliveryRow
			row, err = q.DeviceAssetDelivery(ctx, dbgen.DeviceAssetDeliveryParams{OrganizationID: org, Sha256: sum, EnvironmentID: env})
			plain, sealed = row.Plain, row.Sealed
		case objects.KindBundle:
			plain, err = q.DeviceBundleDelivery(ctx, dbgen.DeviceBundleDeliveryParams{OrganizationID: org, BundleSha256: sum, EnvironmentID: env})
		case objects.KindDelta:
			plain, err = q.DeviceDeltaDelivery(ctx, dbgen.DeviceDeltaDeliveryParams{OrganizationID: org, DeltaSha256: sum, EnvironmentID: env})
		}
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return false, fmt.Errorf("release: object access: %w", err)
	}
	if plain || !sealed {
		return plain, nil
	}
	return s.receivesKey(ctx, d)
}

// receivesKey reports whether a device would be given the content key of a
// confidential release of its environment.
func (s *Service) receivesKey(ctx context.Context, d device.Identity) (bool, error) {
	if s.o.Recipients == nil {
		return false, nil
	}
	_, err := s.o.Recipients.ConfidentialRecipient(ctx, d)
	if _, refused := plxerr.CodeOf(err); refused {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("release: %w", err)
	}
	return true, nil
}

// PersonObject reports whether a principal may download an object because
// an app they may read holds it: a file of its assets, with the permission
// that reading the asset needs; a file or bundle one of its versions names,
// with plugin.read; and a bundle, to view a reconstruction of it.
func (s *Service) PersonObject(ctx context.Context, p auth.Principal, kind objects.Kind, sum []byte) (bool, error) {
	org, err := parseID(p.OrganizationID, "organisation")
	if err != nil {
		return false, err
	}
	allowed := false
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		switch kind {
		case objects.KindAsset:
			held, err := q.AppsHoldingFile(ctx, dbgen.AppsHoldingFileParams{OrganizationID: org, Sha256: sum, Hash: hex.EncodeToString(sum)})
			if err != nil {
				return failure(err, "asset")
			}
			published, err := q.AppsPublishingAsset(ctx, dbgen.AppsPublishingAssetParams{OrganizationID: org, Sha256: sum})
			if err != nil {
				return failure(err, "asset")
			}
			allowed = holdsOnAny(p, held, auth.PluginRead, auth.AppRead) || holdsOnAny(p, published, auth.PluginRead)
		case objects.KindBundle:
			apps, err := q.AppsPublishingBundle(ctx, dbgen.AppsPublishingBundleParams{OrganizationID: org, BundleSha256: sum})
			if err != nil {
				return failure(err, "bundle")
			}
			allowed = holdsOnAny(p, apps, auth.PluginRead, auth.ReconstructionView)
		}
		return nil
	})
	return allowed, err
}

// holdsOnAny reports whether a principal holds one of the permissions on
// one of the apps.
func holdsOnAny(p auth.Principal, apps []pgtype.UUID, want ...auth.Permission) bool {
	for _, app := range apps {
		for _, perm := range want {
			if p.HoldsOnApp(perm, storage.ID(app)) {
				return true
			}
		}
	}
	return false
}
