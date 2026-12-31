// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

// ManifestLifetime is how long a signed manifest is valid when the
// service is given no targets expiry; the worker signs a fresh one when
// fewer than ManifestRefresh remain (REL-031). A configured
// updateMetadata.expiry.targets replaces both, and the refresh is then a
// quarter of the lifetime (SEC-050).
const (
	ManifestLifetime = 7 * 24 * time.Hour
	ManifestRefresh  = 2 * 24 * time.Hour
)

// manifestDepth bounds the manifest's JSON nesting.
const manifestDepth = 8

// ManifestJob asks the worker to sign a channel's manifest.
type ManifestJob struct {
	OrganizationID string `json:"organizationId"`
	ChannelID      string `json:"channelId"`
}

// Kind names the job.
func (ManifestJob) Kind() string { return "manifest.sign" }

// SignedManifest is the signed part of a manifest (REL-030, Appendix
// B.3). Its RFC 8785 canonical JSON is what the signatures cover. It
// carries the metadata fields of ADR-0004 so that the P6 roles can be
// added without changing it.
type SignedManifest struct {
	Type        string `json:"type"`
	SpecVersion int    `json:"specVersion"`
	Role        string `json:"role"`
	// Version is the targets version the snapshot pins (SEC-050). It is
	// absent from a manifest signed before its environment has a root.
	Version         int64           `json:"version,omitempty"`
	App             string          `json:"app"`
	Environment     string          `json:"environment"`
	Channel         string          `json:"channel"`
	ReleaseSequence int64           `json:"releaseSequence"`
	IssuedAt        string          `json:"issuedAt"`
	Expires         string          `json:"expires"`
	AppBundle       SignedBundle    `json:"appBundle"`
	Plugins         []SignedPlugin  `json:"plugins"`
	Control         SignedControl   `json:"control"`
	Experiments     []SignedVariant `json:"experiments"`
	// Config pins the security configuration of the environment when the
	// manifest was signed; it is absent while the environment has only
	// the built-in defaults (SEC-182).
	Config *SignedConfig `json:"config,omitempty"`
	// DevelopmentSession is present only in the manifest of a dev
	// session's bundle, never in a release's (DEV-003, SEC-056).
	DevelopmentSession *SignedDevelopmentSession `json:"developmentSession,omitempty"`
	// Ussd is how to dial the app without a data connection; it is present
	// only when the app hands off and an active short code leads to it
	// (USSD-036).
	Ussd *SignedUssd `json:"ussd,omitempty"`
}

// SignedDevelopmentSession names the dev session a development manifest
// belongs to and the sequence space its release sequence counts in.
type SignedDevelopmentSession struct {
	SessionID     string `json:"sessionId"`
	SequenceSpace uint64 `json:"sequenceSpace"`
}

// CanonicalManifest renders the signed part of a manifest as RFC 8785
// canonical JSON, the bytes its signatures cover.
func CanonicalManifest(doc SignedManifest) ([]byte, error) {
	plain, err := json.Marshal(doc)
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	signed, err := jcs.Canonicalize(plain, manifestDepth)
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	return signed, nil
}

// SignedConfig names a version of the device document of the security
// configuration and its hash, "sha256:<hex>" of the canonical JSON.
type SignedConfig struct {
	Version int64  `json:"version"`
	SHA256  string `json:"sha256"`
}

// SignedBundle describes one bundle a device must end up with.
type SignedBundle struct {
	Hash             string   `json:"hash"`
	Size             int64    `json:"size"`
	RequiredFeatures []string `json:"requiredFeatures"`
	MinRuntime       string   `json:"minRuntime"`
}

// SignedPlugin is one plugin's version and bundle.
type SignedPlugin struct {
	Key     string `json:"key"`
	Version int64  `json:"version"`
	SignedBundle
}

// SignedControl holds the switches a device obeys.
type SignedControl struct {
	KillSwitches  []string `json:"killSwitches"`
	AppKillSwitch bool     `json:"appKillSwitch"`
	Mandatory     bool     `json:"mandatory"`
	Message       string   `json:"message"`
}

// SignedVariant is one experiment assignment; none exist until P9.
type SignedVariant struct {
	Key     string `json:"key"`
	Layer   string `json:"layer"`
	Variant string `json:"variant"`
}

// ManifestSignature is one signature over the signed part.
type ManifestSignature struct {
	KeyID     string `json:"keyid"`
	Algorithm string `json:"alg"`
	Signature string `json:"sig"`
}

// hashRef renders a bundle hash as the manifest names it.
func hashRef(sum []byte) string { return "sha256:" + hex.EncodeToString(sum) }

// parseHashRef reads a "sha256:<hex>" reference.
func parseHashRef(s string) ([]byte, bool) {
	h, ok := strings.CutPrefix(s, "sha256:")
	if !ok {
		return nil, false
	}
	b, err := hex.DecodeString(h)
	return b, err == nil && len(b) == sha256.Size
}

// SignManifest signs the manifest of a channel's current release and its
// controls, and stores it for the api role to serve (SRV-052, REL-031).
// A production environment refuses a backend that keeps keys on disk
// (SEC-056).
func (s *Service) SignManifest(ctx context.Context, job ManifestJob) error {
	if s.o.Signer == nil {
		return errors.New("release: this role cannot sign")
	}
	ch, err := storage.UUID(job.ChannelID)
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: job.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		// The lock orders signing after any promotion in flight, and one
		// signing after another, so the newest manifest always names the
		// channel's newest release: without it a job that read the
		// channel before a promotion could store its older manifest last.
		channel, err := q.GetChannelByIDForUpdate(ctx, ch)
		if err != nil {
			return failure(err, "channel")
		}
		if channel.ReleaseSequence == 0 {
			return nil // nothing to sign until a release is promoted
		}
		env, err := q.GetEnvironment(ctx, channel.EnvironmentID)
		if err != nil {
			return failure(err, "environment")
		}
		if env.Production && !s.o.ProductionSigning {
			return plxerr.New(plxerr.PermissionDenied, "the signing backend keeps keys on disk and cannot sign for production environment %s (SEC-056)", env.Key)
		}
		root, enrolled, err := currentRoot(ctx, q, env)
		if err != nil {
			return err
		}
		if !enrolled {
			signed, err := s.signAndStore(ctx, q, channel, env, 0)
			if err != nil {
				return err
			}
			return s.placeSigned(ctx, q, env, signed)
		}
		return s.publishMetadata(ctx, q, channel, env, root)
	})
	if err != nil {
		return fmt.Errorf("release: sign a manifest: %w", err)
	}
	// A process with both roles serves the new manifest at once; other
	// replicas pick it up within manifestTTL.
	s.manifests.clear()
	s.metadata.clear()
	return nil
}

// signAndStore builds, signs and stores a channel's manifest, and
// records the public key it was signed with. For each host build that
// cannot run the channel's release it also signs a manifest of the newest
// release the build can run, which its devices receive instead (REL-080).
// It returns every release it signed for.
func (s *Service) signAndStore(ctx context.Context, q *dbgen.Queries, channel dbgen.Channel, env dbgen.Environment, version int64) ([]dbgen.Release, error) {
	at := s.now()
	rel, err := q.GetRelease(ctx, dbgen.GetReleaseParams{AppID: env.AppID, Sequence: channel.ReleaseSequence})
	if err != nil {
		return nil, failure(err, "release")
	}
	own, err := s.signRelease(ctx, q, channel, env, rel, signAt{at: at, version: version}, "", pgtype.UUID{}, pgtype.UUID{})
	if err != nil {
		return nil, err
	}
	candidates, err := s.signRollouts(ctx, q, channel, env, signAt{at: at, version: version})
	if err != nil {
		return nil, err
	}
	signed := append([]dbgen.Release{rel}, candidates...)
	builds, err := catalogues(ctx, q, env.AppID)
	if err != nil || len(builds) == 0 {
		return signed, err
	}
	uses, err := nativeUses(rel.NativeUses)
	if err != nil {
		return nil, err
	}
	all, err := q.ListAllReleases(ctx, env.AppID)
	if err != nil {
		return nil, failure(err, "release")
	}
	for _, b := range builds {
		if compiler.Compatible(uses, b.catalogue) {
			continue
		}
		fb, err := fallbackFor(all, rel.Sequence, env.Production, b.catalogue)
		if err != nil {
			return nil, err
		}
		i := slices.IndexFunc(all, func(r dbgen.Release) bool { return r.Sequence == fb })
		if i < 0 {
			continue // no release the build can run: it gets the channel's
		}
		if _, err := s.signRelease(ctx, q, channel, env, all[i], signAt{at: at, version: version}, b.build, own, pgtype.UUID{}); err != nil {
			return nil, err
		}
		signed = append(signed, all[i])
	}
	return signed, nil
}

// signAt is when a manifest is signed and the targets version it carries,
// 0 before the environment has a root.
type signAt struct {
	at      time.Time
	version int64
}

// signRelease signs and stores the manifest of one release on a channel:
// the channel's own when build is "", else build's, signed with own. A
// rollout's candidate is signed for the rollout, not as the channel's.
func (s *Service) signRelease(ctx context.Context, q *dbgen.Queries, channel dbgen.Channel, env dbgen.Environment,
	rel dbgen.Release, when signAt, build string, own, rollout pgtype.UUID,
) (pgtype.UUID, error) {
	doc, err := s.manifestDocument(ctx, q, channel, env, rel, when)
	if err != nil {
		return pgtype.UUID{}, err
	}
	signed, err := CanonicalManifest(doc)
	if err != nil {
		return pgtype.UUID{}, err
	}
	sigs, err := s.SignDocument(ctx, q, env, signed)
	if err != nil {
		return pgtype.UUID{}, err
	}
	sigsJSON, err := json.Marshal(sigs)
	if err != nil {
		return pgtype.UUID{}, fmt.Errorf("release: %w", err)
	}
	id, err := s.newID()
	if err != nil {
		return pgtype.UUID{}, err
	}
	issued, _ := time.Parse(time.RFC3339, doc.IssuedAt)
	expires, _ := time.Parse(time.RFC3339, doc.Expires)
	switch {
	case rollout.Valid:
		_, err = q.InsertRolloutManifest(ctx, dbgen.InsertRolloutManifestParams{
			ID: storage.MustUUID(id), OrganizationID: channel.OrganizationID, ChannelID: channel.ID,
			ReleaseSequence: rel.Sequence, Signed: signed, Signatures: sigsJSON,
			IssuedAt: storage.Timestamp(issued), ExpiresAt: storage.Timestamp(expires), RolloutID: rollout,
		})
	case build == "":
		_, err = q.InsertManifest(ctx, dbgen.InsertManifestParams{
			ID: storage.MustUUID(id), OrganizationID: channel.OrganizationID, ChannelID: channel.ID,
			ReleaseSequence: rel.Sequence, Signed: signed, Signatures: sigsJSON,
			IssuedAt: storage.Timestamp(issued), ExpiresAt: storage.Timestamp(expires),
		})
	default:
		_, err = q.InsertBuildManifest(ctx, dbgen.InsertBuildManifestParams{
			ID: storage.MustUUID(id), OrganizationID: channel.OrganizationID, ChannelID: channel.ID,
			ReleaseSequence: rel.Sequence, Signed: signed, Signatures: sigsJSON,
			IssuedAt: storage.Timestamp(issued), ExpiresAt: storage.Timestamp(expires),
			HostBuild: build, OwnManifestID: own,
		})
	}
	if err != nil {
		return pgtype.UUID{}, failure(err, "manifest")
	}
	if err := s.signTextPack(ctx, q, env, rel); err != nil {
		return pgtype.UUID{}, err
	}
	return storage.MustUUID(id), nil
}

// SignDocument signs a canonical JSON document with the environment's
// manifest key, the key its manifests are signed with, and records the
// key's public half for GetRootKeys (SEC-051). A production environment
// refuses a backend that keeps keys on disk (SEC-056). Only a role given a
// signer can call it. It is how a reconstruction release is signed through
// the normal manifest path (SEC-142).
func (s *Service) SignDocument(ctx context.Context, q *dbgen.Queries, env dbgen.Environment, canonical []byte) ([]ManifestSignature, error) {
	if s.o.Signer == nil {
		return nil, errors.New("release: this role cannot sign")
	}
	if env.Production && !s.o.ProductionSigning {
		return nil, plxerr.New(plxerr.PermissionDenied, "the signing backend keeps keys on disk and cannot sign for production environment %s (SEC-056)", env.Key)
	}
	sig, keyID, err := s.o.Signer.Sign(ctx, env.SigningKeyRef, canonical)
	if err != nil {
		return nil, fmt.Errorf("release: sign the manifest: %w", err)
	}
	pub, _, err := s.o.Signer.PublicKey(ctx, env.SigningKeyRef)
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	if err := q.UpsertEnvironmentKey(ctx, dbgen.UpsertEnvironmentKeyParams{
		EnvironmentID: env.ID, OrganizationID: env.OrganizationID, KeyID: keyID, Algorithm: signing.Algorithm, PublicKey: pub,
		Role: updatemeta.RoleTargets, EnvironmentType: environmentType(env),
	}); err != nil {
		return nil, failure(err, "environment key")
	}
	return []ManifestSignature{{KeyID: keyID, Algorithm: signing.Algorithm, Signature: base64.StdEncoding.EncodeToString(sig)}}, nil
}

// manifestDocument builds the signed part for a release on a channel.
func (s *Service) manifestDocument(ctx context.Context, q *dbgen.Queries, ch dbgen.Channel, env dbgen.Environment, rel dbgen.Release, when signAt) (SignedManifest, error) {
	appVersion, err := q.GetVersionByID(ctx, rel.AppVersionID)
	if err != nil {
		return SignedManifest{}, failure(err, "version")
	}
	versions, err := q.ListReleaseVersions(ctx, rel.ID)
	if err != nil {
		return SignedManifest{}, failure(err, "version")
	}
	control, err := s.controlRow(ctx, q, ch)
	if err != nil {
		return SignedManifest{}, err
	}
	doc := newManifest(env, ch, rel.Sequence, appVersion, versions, control, when.at)
	sealed, err := s.deliveredSealed(ctx, q, env, rel)
	if err != nil {
		return SignedManifest{}, err
	}
	if sealed {
		if err := s.sealManifest(ctx, q, rel, versions, &doc); err != nil {
			return SignedManifest{}, err
		}
	}
	if doc.Ussd, err = s.dialling(ctx, q, env, rel, appVersion); err != nil {
		return SignedManifest{}, err
	}
	doc.Version = when.version
	if lifetime := s.o.Metadata.Expiry.Targets; lifetime > 0 {
		doc.Expires = updatemeta.FormatTime(when.at.Add(lifetime))
	}
	if s.o.SecurityConfig == nil {
		return doc, nil
	}
	ref, err := s.o.SecurityConfig.Current(ctx, q, env.ID)
	if err != nil {
		return SignedManifest{}, fmt.Errorf("release: %w", err)
	}
	if ref.Version > 0 {
		doc.Config = &SignedConfig{Version: ref.Version, SHA256: hashRef(ref.SHA256[:])}
	}
	return doc, nil
}

// newManifest builds the signed part of a channel's manifest. Every list
// is present, empty rather than null, as the runtime's parser requires
// (Appendix B.3); schema/testdata/manifest pins the form both sides read.
func newManifest(env dbgen.Environment, ch dbgen.Channel, sequence int64, appVersion dbgen.PluginVersion,
	versions []dbgen.PluginVersion, control dbgen.ChannelControl, at time.Time,
) SignedManifest {
	now := at.UTC().Truncate(time.Second)
	kills := slices.Sorted(slices.Values(control.KillSwitchPlugins))
	if kills == nil {
		kills = []string{}
	}
	doc := SignedManifest{
		Type: "manifest", SpecVersion: 1, Role: "targets",
		App: storage.ID(env.AppID), Environment: env.Key, Channel: ch.Key, ReleaseSequence: sequence,
		IssuedAt: now.Format(time.RFC3339), Expires: now.Add(ManifestLifetime).Format(time.RFC3339),
		AppBundle: signedBundle(appVersion),
		Plugins:   []SignedPlugin{},
		Control: SignedControl{
			KillSwitches: kills, AppKillSwitch: control.AppKillSwitch,
			Mandatory: control.MandatoryUpdate, Message: control.Message,
		},
		Experiments: []SignedVariant{},
	}
	for _, v := range versions {
		if v.PluginKey == "" {
			continue
		}
		doc.Plugins = append(doc.Plugins, SignedPlugin{Key: v.PluginKey, Version: v.Version, SignedBundle: signedBundle(v)})
	}
	slices.SortFunc(doc.Plugins, func(a, b SignedPlugin) int { return strings.Compare(a.Key, b.Key) })
	return doc
}

func signedBundle(v dbgen.PluginVersion) SignedBundle {
	features := slices.Clone(v.RequiredFeatures)
	if features == nil {
		features = []string{}
	}
	slices.Sort(features)
	return SignedBundle{Hash: hashRef(v.BundleSha256), Size: v.BundleSize, RequiredFeatures: features, MinRuntime: v.MinRuntime}
}

// RefreshManifests signs a fresh manifest for every channel of an
// organisation whose newest one expires within ManifestRefresh, or that
// has none, and returns how many it signed. The worker's maintenance sweep
// runs it.
func (s *Service) RefreshManifests(ctx context.Context, org string) (int, error) {
	if s.o.Signer == nil {
		return 0, nil
	}
	var channels []dbgen.Channel
	err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		channels, err = dbgen.New(tx).ExpiringChannels(ctx, storage.Timestamp(s.now().Add(s.manifestRefresh())))
		return err //nolint:wrapcheck // one statement
	})
	if err != nil {
		return 0, fmt.Errorf("release: %w", err)
	}
	var errs []error
	signed := 0
	for _, c := range channels {
		if err := s.SignManifest(ctx, ManifestJob{OrganizationID: org, ChannelID: storage.ID(c.ID)}); err != nil {
			errs = append(errs, err)
			continue
		}
		signed++
	}
	return signed, errors.Join(errs...)
}

// PurgeManifests deletes expired manifests, keeping each channel's
// newest.
func (s *Service) PurgeManifests(ctx context.Context, org string) (int64, error) {
	var n int64
	err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		n, err = dbgen.New(tx).PurgeManifests(ctx, storage.Timestamp(s.now()))
		return err //nolint:wrapcheck // one statement
	})
	if err != nil {
		return 0, fmt.Errorf("release: %w", err)
	}
	return n, nil
}

// EnqueueEnvironmentManifests asks the worker to sign the manifests of
// every channel of an environment, in the transaction that changed what
// they say; a change of the security configuration needs it (SEC-182).
// What the change seals is not public from that transaction on (SEC-053).
func (s *Service) EnqueueEnvironmentManifests(ctx context.Context, tx pgx.Tx, organizationID, environmentID string) error {
	q := dbgen.New(tx)
	env, err := storage.UUID(environmentID)
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	if err := s.enqueueEnvironmentChannels(ctx, tx, q, organizationID, env); err != nil {
		return err
	}
	org, err := storage.UUID(organizationID)
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	return s.resealEnvironment(ctx, q, org, env)
}

// RoutesChanged asks the worker to sign the manifests of an environment
// whose short codes changed, in the transaction of the change, since they
// say what to dial (USSD-036).
func (s *Service) RoutesChanged(ctx context.Context, tx pgx.Tx, organizationID, environmentID string) error {
	env, err := storage.UUID(environmentID)
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	return s.enqueueEnvironmentChannels(ctx, tx, dbgen.New(tx), organizationID, env)
}

// enqueueEnvironmentChannels asks for the manifest of every channel of an
// environment.
func (s *Service) enqueueEnvironmentChannels(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, organizationID string, env pgtype.UUID) error {
	if s.o.Jobs == nil {
		return nil
	}
	channels, err := q.ListEnvironmentChannelIDs(ctx, env)
	if err != nil {
		return failure(err, "channel")
	}
	for _, c := range channels {
		if err := s.o.Jobs.Enqueue(ctx, tx, ManifestJob{OrganizationID: organizationID, ChannelID: storage.ID(c)}); err != nil {
			return fmt.Errorf("release: %w", err)
		}
	}
	return nil
}

// enqueueManifest asks the worker to sign a channel's manifest, in the
// transaction that changed what it says.
func (s *Service) enqueueManifest(ctx context.Context, tx pgx.Tx, ch dbgen.Channel) error {
	if s.o.Jobs == nil {
		return nil
	}
	if err := s.o.Jobs.Enqueue(ctx, tx, ManifestJob{OrganizationID: storage.ID(ch.OrganizationID), ChannelID: storage.ID(ch.ID)}); err != nil {
		return fmt.Errorf("release: %w", err)
	}
	return nil
}
