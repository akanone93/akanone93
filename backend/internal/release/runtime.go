// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"crypto/ecdh"
	"crypto/sha256"
	"errors"
	"fmt"
	"slices"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
)

// RuntimeRequest is what a server runtime asks about a channel, for one person
// or for nobody in particular (USSD-034). The caller has authenticated the
// runtime and checked that it serves the app and the environment.
type RuntimeRequest struct {
	// RuntimeID and RuntimeName identify the runtime, the name for the audit
	// log alone.
	RuntimeID, RuntimeName string
	// Agreement is the key a content key is wrapped for.
	Agreement                                     *ecdh.PublicKey
	OrganizationID, AppID, EnvironmentID, Channel string
	// Held are the ETags of the manifests the runtime holds.
	Held []string
	// UserHash, Locale and Region place the person in rollouts. Without a
	// UserHash the answer is the channel's own release.
	UserHash, Locale, Region string
}

// RuntimeManifest is the manifest that applies to a request.
type RuntimeManifest struct {
	// NoRelease says that nothing was published to the channel yet; every
	// other field but Varies is unset.
	NoRelease bool
	ETag      string
	// Varies says that the channel serves a rollout, so that the answer holds
	// for this person alone.
	Varies bool
	// Known says that the runtime holds the manifest; the fields below are
	// then unset.
	Known bool
	// Signed is the canonical JSON the signatures cover.
	Signed     []byte
	Signatures []ManifestSignature
	// ContentKey is the key of a confidential release, wrapped for the runtime
	// under bundle.RuntimeKeyInfo; nil when no bundle is sealed.
	ContentKey *bundle.WrappedKey
	// Config is the whole security configuration the manifest pins, as
	// canonical JSON; nil when it pins none.
	Config []byte
}

// RuntimeManifest returns the manifest a server runtime runs for a person: the
// one a device with the same user hash would get, from the same cache
// (USSD-034). It differs from a device's in three things. A text channel has
// no host build, operating system or device class, so a rule on one of them
// includes nobody. The configuration is always the whole one. And the level of
// assurance an environment asks of devices does not apply to a content key: a
// runtime is eligible because an administrator enrolled it (SEC-053,
// USSD-031).
func (s *Service) RuntimeManifest(ctx context.Context, r RuntimeRequest) (RuntimeManifest, error) {
	if r.Channel == tenancy.AuditChannelKey {
		return RuntimeManifest{}, plxerr.New(plxerr.PermissionDenied, "the %s channel holds reconstruction releases and is never served to a runtime (SEC-142)", tenancy.AuditChannelKey)
	}
	req := ManifestRequest{
		OrganizationID: r.OrganizationID, AppID: r.AppID, EnvironmentID: r.EnvironmentID, Channel: channelOrDefault(r.Channel),
		Targeting: Targeting{UserHash: r.UserHash, Locale: r.Locale, Region: r.Region},
	}
	var out RuntimeManifest
	var err error
	if s.rollouts != nil {
		if out.Varies, err = s.rollouts.ServesRollout(ctx, req); err != nil {
			return RuntimeManifest{}, fmt.Errorf("release: %w", err)
		}
	}
	var base cachedManifest
	if r.UserHash != "" {
		base, err = s.manifestFor(ctx, req)
	} else {
		base, err = s.latestManifest(ctx, req.OrganizationID, req.EnvironmentID, req.Channel, "")
	}
	if err != nil {
		return RuntimeManifest{}, err
	}
	if base.none {
		out.NoRelease = true
		return out, nil
	}
	out.ETag = etag(base.id[:])
	if slices.Contains(r.Held, out.ETag) {
		out.Known = true
		return out, nil
	}
	out.Signed, out.Signatures = base.signed, base.signatures
	if out.Config, err = s.pinnedConfig(ctx, req, base.doc); err != nil {
		return RuntimeManifest{}, err
	}
	if base.doc.confidential() {
		if out.ContentKey, err = s.runtimeContentKey(ctx, r, base.doc); err != nil {
			return RuntimeManifest{}, err
		}
	}
	return out, nil
}

// pinnedConfig returns the security configuration a manifest pins (SEC-182).
func (s *Service) pinnedConfig(ctx context.Context, r ManifestRequest, doc SignedManifest) ([]byte, error) {
	if doc.Config == nil {
		return nil, nil
	}
	if s.o.SecurityConfig == nil {
		return nil, errors.New("release: a manifest pins a security configuration this process does not read")
	}
	// The patch from nothing is the document itself.
	d, err := s.o.SecurityConfig.Deliver(ctx, seccfg.Scope{
		OrganizationID: r.OrganizationID, AppID: r.AppID, EnvironmentID: r.EnvironmentID,
	}, 0, doc.Config.Version)
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	if len(d.Patch) == 0 {
		return nil, fmt.Errorf("release: version %d of the security configuration, which a manifest pins, is not kept", doc.Config.Version)
	}
	return d.Patch, nil
}

// runtimeContentKey wraps a release's content key for a runtime. The first
// delivery of each release to each runtime is audited before the key leaves.
func (s *Service) runtimeContentKey(ctx context.Context, r RuntimeRequest, doc SignedManifest) (*bundle.WrappedKey, error) {
	if s.o.Crypter == nil {
		return nil, plxerr.New(plxerr.ConfidentialKeyUnavailable, "this server cannot deliver confidential content keys")
	}
	if r.Agreement == nil {
		return nil, errors.New("release: the runtime has no agreement key")
	}
	releaseID, key, err := s.openContentKey(ctx, r.OrganizationID, r.AppID, doc.ReleaseSequence)
	if err != nil {
		return nil, err
	}
	defer clear(key)
	w, err := bundle.WrapContentKey(key, r.Agreement, bundle.RuntimeKeyInfo(r.RuntimeID, doc.App, doc.Environment, doc.ReleaseSequence), nil)
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	if err := s.auditContentKey(ctx, r, releaseID, doc); err != nil {
		return nil, err
	}
	return &w, nil
}

// auditContentKey records that a runtime was given the key of a release,
// unless that was recorded before.
func (s *Service) auditContentKey(ctx context.Context, r RuntimeRequest, releaseID string, doc SignedManifest) error {
	runtime, err := storage.UUID(r.RuntimeID)
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: r.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		first, err := dbgen.New(tx).RecordRuntimeContentKey(ctx, dbgen.RecordRuntimeContentKeyParams{
			ReleaseID: storage.MustUUID(releaseID), RuntimeID: runtime, OrganizationID: storage.MustUUID(r.OrganizationID),
			DeliveredAt: storage.Timestamp(s.now()),
		})
		if err != nil {
			return failure(err, "content key delivery")
		}
		if first == 0 {
			return nil
		}
		_, err = s.o.Audit.Append(ctx, tx, audit.Entry{
			OrganizationID: r.OrganizationID, Actor: audit.Actor{Kind: "server_runtime", ID: r.RuntimeID, Display: r.RuntimeName},
			Action: audit.RuntimeContentKeyDelivered, TargetKind: "release", TargetID: releaseID,
			Detail: fmt.Sprintf("release %d of app %s in %s", doc.ReleaseSequence, r.AppID, doc.Environment),
		})
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	return nil
}

// RuntimeBundle returns the bytes of a bundle for a server runtime, by the
// hash a manifest names it with. A hash is no permission: the bundle is given
// only when a manifest that was signed for a channel of the environment names
// it, so the plain bundle of a release the environment delivers sealed is not
// (SEC-053, ADR-0117).
func (s *Service) RuntimeBundle(ctx context.Context, organizationID, environmentID string, sum []byte) ([]byte, error) {
	env, err := storage.UUID(environmentID)
	if err != nil || len(sum) != sha256.Size {
		return nil, plxerr.New(plxerr.ResourceNotFound, "no manifest of the environment names this bundle")
	}
	var named bool
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organizationID}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		named, err = dbgen.New(tx).ManifestNamesBundle(ctx, dbgen.ManifestNamesBundleParams{
			OrganizationID: storage.MustUUID(organizationID), Sha256: sum, EnvironmentID: env, ExceptChannel: tenancy.AuditChannelKey,
		})
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return nil, fmt.Errorf("release: find the manifest of a bundle: %w", err)
	}
	if !named {
		return nil, plxerr.New(plxerr.ResourceNotFound, "no manifest of the environment names this bundle")
	}
	return s.load(ctx, sum)
}
