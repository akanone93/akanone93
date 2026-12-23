-- Who may download a stored object (ADR-0117, DEP-041, AST-001, SEC-053).

-- name: ObjectAccessEnforced :one
SELECT (enforced_at IS NOT NULL)::bool FROM object_access;

-- name: EnforceObjectAccess :execrows
UPDATE object_access SET enforced_at = now() WHERE enforced_at IS NULL;

-- name: IsPublicObject :one
-- The one question asked without an organisation.
SELECT EXISTS (SELECT 1 FROM public_objects WHERE kind = $1 AND sha256 = $2);

-- name: RecordVersionAssets :exec
INSERT INTO plugin_version_assets (plugin_version_id, organization_id, sha256)
SELECT v.id, v.organization_id, f.sha256
  FROM plugin_versions v, unnest(sqlc.arg(files)::bytea[]) AS f (sha256)
 WHERE v.id = sqlc.arg(plugin_version_id)
ON CONFLICT DO NOTHING;

-- name: MarkVersionAssetsRecorded :exec
UPDATE plugin_versions SET assets_recorded_at = now() WHERE id = $1;

-- name: ListUnrecordedVersions :many
-- Versions whose files were not recorded yet.
SELECT * FROM plugin_versions
 WHERE organization_id = $1 AND assets_recorded_at IS NULL AND id > sqlc.arg(after)::uuid
 ORDER BY id
 LIMIT sqlc.arg(page_size);

-- name: ListUnrecordedVersionsOfReleases :many
SELECT * FROM plugin_versions
 WHERE assets_recorded_at IS NULL
   AND id IN (SELECT plugin_version_id FROM release_versions WHERE release_id = ANY (sqlc.arg(releases)::uuid[]))
 ORDER BY id;

-- name: LockObjectAccess :exec
-- Orders, for the rest of the transaction, the changes that decide which
-- objects of an organisation are public: whether a version is depends on
-- every release that holds it, so two transactions that change them must
-- see each other. It is taken last, after every other lock.
SELECT pg_advisory_xact_lock(hashtextextended('plux.object-access:' || sqlc.arg(organization_id)::uuid::text, 0));

-- name: RecordReleaseEnvironment :execrows
-- Notes that a release was made in or delivered to an environment, and
-- whether it is sealed there; no row changes when both were known.
INSERT INTO release_environments (release_id, environment_id, organization_id, delivered, sealed)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (release_id, environment_id) DO UPDATE
   SET delivered = release_environments.delivered OR EXCLUDED.delivered, sealed = EXCLUDED.sealed
 WHERE release_environments.sealed <> EXCLUDED.sealed OR (EXCLUDED.delivered AND NOT release_environments.delivered);

-- name: SetEnvironmentSealing :many
-- Applies an environment's confidentialBundles setting to its releases:
-- every one is sealed when it requires that, those made confidential when
-- it allows it. Returns the releases that changed.
UPDATE release_environments e
   SET sealed = sqlc.arg(required)::bool OR (sqlc.arg(optional)::bool AND r.confidential)
  FROM releases r
 WHERE e.environment_id = $1 AND r.id = e.release_id
   AND e.sealed <> (sqlc.arg(required)::bool OR (sqlc.arg(optional)::bool AND r.confidential))
RETURNING e.release_id;

-- name: WithdrawVersions :execrows
-- Takes out of the public table the versions no release sealed in no
-- environment holds any more: those of the releases named, or with none
-- every version of the organisation.
DELETE FROM public_grants g
 WHERE g.organization_id = $1 AND g.plugin_version_id IS NOT NULL
   AND (sqlc.narg(releases)::uuid[] IS NULL
        OR g.plugin_version_id IN (SELECT plugin_version_id FROM release_versions WHERE release_id = ANY (sqlc.narg(releases)::uuid[])))
   AND NOT EXISTS (
       SELECT 1 FROM release_versions rv
        WHERE rv.plugin_version_id = g.plugin_version_id
          AND EXISTS (SELECT 1 FROM release_environments e WHERE e.release_id = rv.release_id)
          AND NOT EXISTS (SELECT 1 FROM release_environments e WHERE e.release_id = rv.release_id AND e.sealed));

-- name: GrantVersions :many
-- Makes public the versions that a release sealed in no environment holds
-- and whose files are recorded, of the releases named or of the whole
-- organisation; returns the grants made now.
INSERT INTO public_grants (organization_id, plugin_version_id)
SELECT v.organization_id, v.id FROM plugin_versions v
 WHERE v.organization_id = $1 AND v.assets_recorded_at IS NOT NULL
   AND (sqlc.narg(releases)::uuid[] IS NULL
        OR v.id IN (SELECT plugin_version_id FROM release_versions WHERE release_id = ANY (sqlc.narg(releases)::uuid[])))
   AND NOT EXISTS (SELECT 1 FROM public_grants g WHERE g.plugin_version_id = v.id)
   AND EXISTS (
       SELECT 1 FROM release_versions rv
        WHERE rv.plugin_version_id = v.id
          AND EXISTS (SELECT 1 FROM release_environments e WHERE e.release_id = rv.release_id)
          AND NOT EXISTS (SELECT 1 FROM release_environments e WHERE e.release_id = rv.release_id AND e.sealed))
ON CONFLICT (plugin_version_id) DO NOTHING
RETURNING id;

-- name: PublishGrantedVersions :exec
-- Lists the objects of versions made public: their files, their bundle and
-- the deltas to it. The source map is not among them.
INSERT INTO public_objects (kind, sha256, grant_id)
SELECT 'assets', a.sha256, g.id
  FROM public_grants g JOIN plugin_version_assets a ON a.plugin_version_id = g.plugin_version_id
 WHERE g.id = ANY (sqlc.arg(grants)::uuid[])
UNION
SELECT 'bundles', v.bundle_sha256, g.id
  FROM public_grants g JOIN plugin_versions v ON v.id = g.plugin_version_id
 WHERE g.id = ANY (sqlc.arg(grants)::uuid[])
UNION
SELECT 'deltas', d.delta_sha256, g.id
  FROM public_grants g
  JOIN plugin_versions v ON v.id = g.plugin_version_id
  JOIN deltas d ON d.organization_id = v.organization_id AND d.to_sha256 = v.bundle_sha256
 WHERE g.id = ANY (sqlc.arg(grants)::uuid[])
ON CONFLICT DO NOTHING;

-- name: PublishDelta :exec
-- A delta to a public bundle is public as the bundle is.
INSERT INTO public_objects (kind, sha256, grant_id)
SELECT 'deltas', sqlc.arg(delta_sha256)::bytea, g.id
  FROM public_grants g JOIN plugin_versions v ON v.id = g.plugin_version_id
 WHERE v.organization_id = $1 AND v.bundle_sha256 = sqlc.arg(to_sha256)
ON CONFLICT DO NOTHING;

-- name: GrantSealedBundles :exec
-- The sealed copies of a confidential release are ciphertext: anyone may
-- download them, and only an eligible device gets the key (SEC-053).
INSERT INTO public_grants (organization_id, release_id)
SELECT DISTINCT b.organization_id, b.release_id FROM release_confidential_bundles b
 WHERE b.organization_id = $1
   AND (sqlc.narg(releases)::uuid[] IS NULL OR b.release_id = ANY (sqlc.narg(releases)::uuid[]))
ON CONFLICT (release_id) DO NOTHING;

-- name: PublishSealedBundles :exec
INSERT INTO public_objects (kind, sha256, grant_id)
SELECT 'bundles', b.bundle_sha256, g.id
  FROM release_confidential_bundles b JOIN public_grants g ON g.release_id = b.release_id
 WHERE b.organization_id = $1
   AND (sqlc.narg(releases)::uuid[] IS NULL OR b.release_id = ANY (sqlc.narg(releases)::uuid[]))
ON CONFLICT DO NOTHING;

-- name: ListUnplacedReleases :many
-- Releases no environment was noted for: made before the table was, or by
-- a server that does not know it.
SELECT r.* FROM releases r
 WHERE r.organization_id = $1 AND r.id > sqlc.arg(after)::uuid
   AND NOT EXISTS (SELECT 1 FROM release_environments e WHERE e.release_id = r.id)
 ORDER BY r.id
 LIMIT sqlc.arg(page_size);

-- name: ListReleasePlaces :many
-- The environments a release was made in or delivered to, from what else
-- is stored about it: its promotions, the channels that point at it, the
-- manifests signed for it, the rollouts it is the candidate of, and, for a
-- release promoted to production before promotions were recorded, every
-- production environment of its app.
SELECT sqlc.embed(e),
       (EXISTS (SELECT 1 FROM channel_promotions p WHERE p.release_id = r.id AND p.environment_id = e.id)
        OR EXISTS (SELECT 1 FROM channels c WHERE c.environment_id = e.id AND c.release_sequence = r.sequence)
        OR EXISTS (SELECT 1 FROM manifests m JOIN channels c ON c.id = m.channel_id
                    WHERE c.environment_id = e.id AND m.release_sequence = r.sequence)
        OR EXISTS (SELECT 1 FROM rollouts o WHERE o.environment_id = e.id AND o.candidate_sequence = r.sequence)
        OR (r.production AND e.production))::bool AS delivered
  FROM releases r JOIN environments e ON e.app_id = r.app_id
 WHERE r.id = $1
   AND (e.id = r.environment_id
        OR EXISTS (SELECT 1 FROM channel_promotions p WHERE p.release_id = r.id AND p.environment_id = e.id)
        OR EXISTS (SELECT 1 FROM channels c WHERE c.environment_id = e.id AND c.release_sequence = r.sequence)
        OR EXISTS (SELECT 1 FROM manifests m JOIN channels c ON c.id = m.channel_id
                    WHERE c.environment_id = e.id AND m.release_sequence = r.sequence)
        OR EXISTS (SELECT 1 FROM rollouts o WHERE o.environment_id = e.id AND o.candidate_sequence = r.sequence)
        OR (r.production AND e.production))
 ORDER BY e.id;

-- name: DeviceAssetDelivery :one
-- Whether a release delivered in an environment names a file: one the
-- environment delivers plain, and one it delivers sealed.
SELECT EXISTS (SELECT 1 FROM plugin_version_assets a
                 JOIN release_versions rv ON rv.plugin_version_id = a.plugin_version_id
                 JOIN release_environments e ON e.release_id = rv.release_id
                WHERE a.organization_id = $1 AND a.sha256 = $2 AND e.environment_id = $3 AND e.delivered AND NOT e.sealed)::bool AS plain,
       EXISTS (SELECT 1 FROM plugin_version_assets a
                 JOIN release_versions rv ON rv.plugin_version_id = a.plugin_version_id
                 JOIN release_environments e ON e.release_id = rv.release_id
                WHERE a.organization_id = $1 AND a.sha256 = $2 AND e.environment_id = $3 AND e.delivered AND e.sealed)::bool AS sealed;

-- name: DeviceBundleDelivery :one
-- Whether an environment delivers a bundle plain.
SELECT EXISTS (SELECT 1 FROM plugin_versions v
                 JOIN release_versions rv ON rv.plugin_version_id = v.id
                 JOIN release_environments e ON e.release_id = rv.release_id
                WHERE v.organization_id = $1 AND v.bundle_sha256 = $2 AND e.environment_id = $3 AND e.delivered AND NOT e.sealed)::bool;

-- name: DeviceDeltaDelivery :one
-- Whether an environment delivers the bundle a delta makes plain.
SELECT EXISTS (SELECT 1 FROM deltas d
                 JOIN plugin_versions v ON v.organization_id = d.organization_id AND v.bundle_sha256 = d.to_sha256
                 JOIN release_versions rv ON rv.plugin_version_id = v.id
                 JOIN release_environments e ON e.release_id = rv.release_id
                WHERE d.organization_id = $1 AND d.delta_sha256 = $2 AND e.environment_id = $3 AND e.delivered AND NOT e.sealed)::bool;

-- name: AppsPublishingAsset :many
SELECT DISTINCT v.app_id FROM plugin_version_assets a JOIN plugin_versions v ON v.id = a.plugin_version_id
 WHERE a.organization_id = $1 AND a.sha256 = $2;

-- name: AppsPublishingBundle :many
SELECT DISTINCT app_id FROM plugin_versions WHERE organization_id = $1 AND bundle_sha256 = $2;

-- name: AppsHoldingFile :many
-- The apps with a current asset that a file is, or is a form of.
SELECT DISTINCT app_id FROM assets
 WHERE organization_id = $1 AND deleted_at IS NULL
   AND (sha256 = $2 OR variants @> jsonb_build_array(jsonb_build_object('sha256', sqlc.arg(hash)::text)));

-- name: DropDevSessionAssets :exec
-- Forgets the files a session's current draft no longer names.
DELETE FROM dev_session_assets WHERE session_id = $1 AND NOT (sha256 = ANY (sqlc.arg(files)::bytea[]));

-- name: AddDevSessionAssets :exec
INSERT INTO dev_session_assets (session_id, organization_id, sha256)
SELECT s.id, s.organization_id, f.sha256
  FROM dev_sessions s, unnest(sqlc.arg(files)::bytea[]) AS f (sha256)
 WHERE s.id = sqlc.arg(session_id)
ON CONFLICT DO NOTHING;

-- name: ListDevSessionsNamingAsset :many
-- The sessions a device is paired with, under the key it proved to hold,
-- whose current draft names a file; the caller checks that one is live.
SELECT s.* FROM dev_sessions s
  JOIN dev_session_devices d ON d.session_id = s.id
  JOIN dev_session_assets a ON a.session_id = s.id
 WHERE d.device_id = sqlc.arg(device_id)::text AND d.dpop_thumbprint = sqlc.arg(dpop_thumbprint)::text AND d.revoked_at IS NULL
   AND s.app_id = sqlc.arg(app_id) AND s.environment_id = sqlc.arg(environment_id) AND s.ended_at IS NULL
   AND a.sha256 = sqlc.arg(sha256);
