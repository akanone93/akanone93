-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- name: LockUssdAdapterOrganization :exec
-- Serialises the creation of connections of one organisation, so that two at
-- once cannot both take the last place the limit allows.
SELECT pg_advisory_xact_lock(hashtextextended('plux.ussd_adapters/' || sqlc.arg(organization_id)::text, 0));

-- name: CountUssdAdapters :one
SELECT count(*) FROM ussd_adapters;

-- name: InsertUssdAdapter :exec
INSERT INTO ussd_adapters (id, organization_id, name, profile, kind, values, allowed_networks, region, path_secret_hash, created_at, updated_at, created_by, updated_by)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, sqlc.arg(at), sqlc.arg(at), sqlc.arg(by), sqlc.arg(by));

-- name: GetUssdAdapter :one
SELECT * FROM ussd_adapters WHERE id = $1;

-- name: LockUssdAdapter :one
SELECT * FROM ussd_adapters WHERE id = $1 FOR UPDATE;

-- name: UpdateUssdAdapter :exec
UPDATE ussd_adapters
   SET version = version + 1, name = $2, values = $3, allowed_networks = $4, region = $5, enabled = $6,
       updated_at = sqlc.arg(at), updated_by = sqlc.arg(by)
 WHERE id = $1;

-- name: DeleteUssdAdapter :exec
DELETE FROM ussd_adapters WHERE id = $1;

-- name: ListUssdAdapters :many
-- The connections with the names of their secrets, the codes they serve and
-- what the instances said since a time. One instance with a working
-- connection is enough, because instances stand in for each other.
SELECT sqlc.embed(a),
       ARRAY(SELECT s.name FROM ussd_adapter_secrets s WHERE s.adapter_id = a.id ORDER BY s.name)::text[] AS secrets_set,
       ARRAY(SELECT c.id FROM short_codes c WHERE c.adapter_id = a.id ORDER BY c.id)::uuid[] AS short_code_ids,
       EXISTS (SELECT 1 FROM ussd_adapter_status t WHERE t.adapter_id = a.id AND t.at > sqlc.arg(since) AND t.ready)::boolean AS ready,
       coalesce((SELECT t.problem FROM ussd_adapter_status t
                  WHERE t.adapter_id = a.id AND t.at > sqlc.arg(since) AND NOT t.ready
                  ORDER BY t.at DESC, t.instance LIMIT 1), '')::text AS problem
  FROM ussd_adapters a
 WHERE a.id > sqlc.arg(after_id)::uuid AND (sqlc.narg(only_id)::uuid IS NULL OR a.id = sqlc.narg(only_id)::uuid)
 ORDER BY a.id
 LIMIT sqlc.arg(page_size);

-- name: ListUssdAdapterSecretNames :many
SELECT name FROM ussd_adapter_secrets WHERE adapter_id = $1 ORDER BY name;

-- name: ListUssdAdapterSecrets :many
-- The sealed secrets, for the one call that opens them.
SELECT * FROM ussd_adapter_secrets WHERE adapter_id = $1 ORDER BY name;

-- name: PutUssdAdapterSecret :exec
INSERT INTO ussd_adapter_secrets (adapter_id, organization_id, name, ciphertext, wrapped_key, key_id)
VALUES ($1, $2, $3, $4, $5, $6)
ON CONFLICT (adapter_id, name) DO UPDATE
   SET ciphertext = excluded.ciphertext, wrapped_key = excluded.wrapped_key, key_id = excluded.key_id;

-- name: DeleteUssdAdapterSecret :exec
DELETE FROM ussd_adapter_secrets WHERE adapter_id = $1 AND name = $2;

-- name: SetShortCodeAdapter :one
UPDATE short_codes SET adapter_id = sqlc.arg(adapter_id)::uuid WHERE id = $1 RETURNING *;

-- name: PutShortCodeStandby :exec
INSERT INTO short_code_standby (short_code_id, organization_id, adapter_id)
VALUES ($1, $2, $3)
ON CONFLICT (short_code_id) DO UPDATE SET adapter_id = excluded.adapter_id;

-- name: ListActiveCodesOfAdapter :many
SELECT code, country FROM short_codes WHERE adapter_id = sqlc.arg(adapter_id)::uuid AND state = 'active' ORDER BY country, code;

-- name: ListEnabledUssdAdapters :many
-- What an instance of the ussd role is to run.
SELECT id, organization_id, profile, kind, values, allowed_networks, path_secret_hash, version
  FROM ussd_adapters
 WHERE enabled
 ORDER BY id;

-- name: ReportUssdAdapterStatus :exec
-- A connection that was removed since it was listed takes no status.
INSERT INTO ussd_adapter_status (adapter_id, organization_id, instance, ready, problem, at)
SELECT a.id, a.organization_id, sqlc.arg(instance), sqlc.arg(ready), sqlc.arg(problem), sqlc.arg(at)
  FROM ussd_adapters a
 WHERE a.id = sqlc.arg(adapter_id)
ON CONFLICT (adapter_id, instance) DO UPDATE SET ready = excluded.ready, problem = excluded.problem, at = excluded.at;

-- name: ForgetUssdAdapterStatus :exec
-- Removes what an instance said about connections it does not run any more,
-- and what instances said that are gone.
DELETE FROM ussd_adapter_status
 WHERE (instance = sqlc.arg(instance) AND adapter_id <> ALL (sqlc.arg(running)::uuid[])) OR at < sqlc.arg(before);
