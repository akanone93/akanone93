-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- name: LockServerRuntimes :exec
-- Serialises enrolments, so that two at once cannot both take the last place
-- the limit allows.
SELECT pg_advisory_xact_lock(hashtextextended('plux.server_runtimes', 0));

-- name: CountActiveServerRuntimes :one
SELECT count(*) FROM server_runtimes WHERE status = 'active';

-- name: InsertServerRuntime :one
INSERT INTO server_runtimes (id, name, workload_identity, created_by, created_at)
VALUES ($1, $2, $3, $4, $5)
RETURNING *;

-- name: InsertServerRuntimeKey :exec
INSERT INTO server_runtime_keys (runtime_id, generation, proof_thumbprint, proof_key, agreement_key, certificate_sha256, backend, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8);

-- name: InsertServerRuntimeScope :exec
INSERT INTO server_runtime_scopes (runtime_id, organization_id, app_id) VALUES ($1, $2, $3);

-- name: DeleteServerRuntimeScopes :exec
DELETE FROM server_runtime_scopes WHERE runtime_id = $1;

-- name: ListServerRuntimes :many
SELECT * FROM server_runtimes WHERE id > sqlc.arg(after_id)::uuid ORDER BY id LIMIT sqlc.arg(page_size);

-- name: GetServerRuntime :one
SELECT * FROM server_runtimes WHERE id = $1;

-- name: LockServerRuntime :one
SELECT * FROM server_runtimes WHERE id = $1 FOR UPDATE;

-- name: ListServerRuntimeKeys :many
-- The key generations of some runtimes, the newest first.
SELECT * FROM server_runtime_keys WHERE runtime_id = ANY (sqlc.arg(runtime_ids)::uuid[]) ORDER BY runtime_id, generation DESC;

-- name: ListServerRuntimeScopes :many
SELECT * FROM server_runtime_scopes WHERE runtime_id = ANY (sqlc.arg(runtime_ids)::uuid[])
 ORDER BY runtime_id, organization_id, app_id NULLS FIRST;

-- name: RetireServerRuntimeKeys :exec
-- Lets the generations before one work until a time at most. It never gives a
-- generation more time than it had.
UPDATE server_runtime_keys
   SET retired_at = least(retired_at, sqlc.arg(retired_at)::timestamptz)
 WHERE runtime_id = $1 AND generation < sqlc.arg(before);

-- name: UseServerRuntimeKey :exec
UPDATE server_runtime_keys SET first_used_at = sqlc.arg(first_used_at)
 WHERE runtime_id = $1 AND generation = $2 AND first_used_at IS NULL;

-- name: SeeServerRuntime :exec
-- Records that a runtime was seen, unless that was recorded since a time.
UPDATE server_runtimes SET last_seen_at = sqlc.arg(seen_at)::timestamptz
 WHERE id = $1 AND (last_seen_at IS NULL OR last_seen_at <= sqlc.arg(unless_since)::timestamptz);

-- name: RevokeServerRuntime :exec
UPDATE server_runtimes
   SET status = 'revoked', revoked_at = sqlc.arg(revoked_at), revoked_by = sqlc.arg(revoked_by), revoked_reason = sqlc.arg(reason)
 WHERE id = $1 AND status = 'active';

-- name: FindAppOrganization :one
-- The organisation of an app that is not in the trash. The caller declares
-- the ussd scope, under which apps of every organisation are read.
SELECT organization_id FROM apps WHERE id = $1 AND deleted_at IS NULL;

-- name: ListServedEnvironments :many
-- The environments of an app, or with no app of every app of the
-- transaction's organisation, leaving out apps in the trash.
SELECT e.id, e.key, e.production, e.app_id, a.key AS app_key
  FROM environments e JOIN apps a ON a.id = e.app_id
 WHERE a.deleted_at IS NULL AND (sqlc.narg(app_id)::uuid IS NULL OR a.id = sqlc.narg(app_id)::uuid)
 ORDER BY a.key, e.key;

-- name: LockTextChannelKeys :exec
-- Serialises the creation of an app's keys, so that two calls that find none
-- make one.
SELECT pg_advisory_xact_lock(hashtextextended('plux.text_channel_keys/' || sqlc.arg(app_id)::text, 0));

-- name: ListTextChannelKeys :many
-- An app's keys, the current one first.
SELECT * FROM text_channel_keys WHERE app_id = $1 ORDER BY created_at DESC, id DESC;

-- name: InsertTextChannelKey :one
INSERT INTO text_channel_keys (id, organization_id, app_id, sealed, created_at) VALUES ($1, $2, $3, $4, $5)
RETURNING *;

-- name: RecordTextChannelKeyDelivery :execrows
-- One row when the delivery is to be audited: the first of a key to a runtime
-- since a time.
INSERT INTO text_channel_key_deliveries (key_id, runtime_id, organization_id, audited_at)
VALUES ($1, $2, $3, sqlc.arg(audited_at))
ON CONFLICT (key_id, runtime_id) DO UPDATE SET audited_at = excluded.audited_at
 WHERE text_channel_key_deliveries.audited_at <= sqlc.arg(unless_since)::timestamptz;

-- name: RecordRuntimeContentKey :execrows
-- One row when the delivery is to be audited: the first of a release's
-- content key to a runtime.
INSERT INTO server_runtime_content_keys (release_id, runtime_id, organization_id, delivered_at)
VALUES ($1, $2, $3, $4)
ON CONFLICT DO NOTHING;

-- name: ManifestNamesBundle :one
-- Whether a manifest that was signed for a channel of an environment names a
-- bundle. The releases that hold the bundle are found by its hash, and only
-- their manifests are searched: whether one names the plain or the sealed
-- copy is written nowhere else.
SELECT EXISTS (
    SELECT 1
      FROM (SELECT rv.release_id
              FROM plugin_versions v JOIN release_versions rv ON rv.plugin_version_id = v.id
             WHERE v.organization_id = sqlc.arg(organization_id) AND v.bundle_sha256 = sqlc.arg(sha256)
             UNION
            SELECT b.release_id
              FROM release_confidential_bundles b
             WHERE b.organization_id = sqlc.arg(organization_id) AND b.bundle_sha256 = sqlc.arg(sha256)) held
      JOIN releases r ON r.id = held.release_id
      JOIN environments e ON e.app_id = r.app_id AND e.id = sqlc.arg(environment_id)
      JOIN channels c ON c.environment_id = e.id AND c.key <> sqlc.arg(except_channel)::text
      JOIN manifests m ON m.channel_id = c.id AND m.release_sequence = r.sequence
     WHERE position(convert_to('sha256:' || encode(sqlc.arg(sha256), 'hex'), 'UTF8') IN m.signed) > 0
)::bool;
