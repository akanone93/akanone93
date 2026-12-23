-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The user-data store hosted by Plux (CHN-016, ADR-0128). A person and the
-- key of a record are hashes under a data key of the app, so after a rotation
-- both have one hash per key that is still in use; the queries take them all.

-- name: LockUserData :exec
-- Lets one writer at a time change the records of a person.
SELECT pg_advisory_xact_lock(sqlc.arg(person)::bigint);

-- name: LockUserDataShared :exec
-- Keeps writers away while the records of a person are read.
SELECT pg_advisory_xact_lock_shared(sqlc.arg(person)::bigint);

-- name: UserDataKeysInUse :many
-- The data keys an environment still has records of. It steps through the
-- index from key to key, so it costs the same for any number of records.
WITH RECURSIVE used AS (
    (SELECT d.key_id FROM user_data d
      WHERE d.app_id = sqlc.arg(app_id) AND d.environment_id = sqlc.arg(environment_id)
      ORDER BY d.key_id LIMIT 1)
    UNION ALL
    SELECT (SELECT d.key_id FROM user_data d
             WHERE d.app_id = sqlc.arg(app_id) AND d.environment_id = sqlc.arg(environment_id) AND d.key_id > used.key_id
             ORDER BY d.key_id LIMIT 1)
      FROM used WHERE used.key_id IS NOT NULL
)
SELECT used.key_id::uuid AS key_id FROM used WHERE used.key_id IS NOT NULL;

-- name: GetUserData :one
SELECT key_id, user_hash, key_hash, record, version
  FROM user_data
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id) AND environment_id = sqlc.arg(environment_id)
   AND user_hash = ANY (sqlc.arg(user_hashes)::bytea[]) AND collection = sqlc.arg(collection)
   AND key_hash = ANY (sqlc.arg(key_hashes)::bytea[]) AND expires_at > sqlc.arg(now);

-- name: GetUserDataVersion :one
SELECT version, size
  FROM user_data
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id) AND environment_id = sqlc.arg(environment_id)
   AND user_hash = ANY (sqlc.arg(user_hashes)::bytea[]) AND collection = sqlc.arg(collection)
   AND key_hash = ANY (sqlc.arg(key_hashes)::bytea[]) AND expires_at > sqlc.arg(now);

-- name: ListUserData :many
SELECT key_id, user_hash, key_hash, record, version
  FROM user_data
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id) AND environment_id = sqlc.arg(environment_id)
   AND user_hash = ANY (sqlc.arg(user_hashes)::bytea[]) AND collection = sqlc.arg(collection)
   AND expires_at > sqlc.arg(now);

-- name: UserDataUsage :one
-- What a person holds beside one record: the bytes in the environment and the
-- records in the record's collection.
SELECT coalesce(sum(size), 0)::bigint AS bytes, count(*) FILTER (WHERE collection = sqlc.arg(collection)) AS records
  FROM user_data
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id) AND environment_id = sqlc.arg(environment_id)
   AND user_hash = ANY (sqlc.arg(user_hashes)::bytea[]) AND expires_at > sqlc.arg(now)
   AND NOT (collection = sqlc.arg(collection) AND key_hash = ANY (sqlc.arg(key_hashes)::bytea[]));

-- name: PutUserData :exec
-- An expired record at the same place is overwritten: it is as if it were not
-- there.
INSERT INTO user_data (organization_id, app_id, environment_id, user_hash, collection, key_hash, key_id, record, version, size, updated_at, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
ON CONFLICT (app_id, environment_id, user_hash, collection, key_hash) DO UPDATE
   SET record = excluded.record, version = excluded.version, size = excluded.size,
       updated_at = excluded.updated_at, expires_at = excluded.expires_at;

-- name: DeleteUserData :exec
DELETE FROM user_data
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id) AND environment_id = sqlc.arg(environment_id)
   AND user_hash = ANY (sqlc.arg(user_hashes)::bytea[]) AND collection = sqlc.arg(collection)
   AND key_hash = ANY (sqlc.arg(key_hashes)::bytea[]);

-- name: RenewUserData :exec
-- Keeps the records of a person who uses the app. Those renewed lately are
-- left alone, so that not every write touches every record.
UPDATE user_data
   SET expires_at = sqlc.arg(expires_at)
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id) AND environment_id = sqlc.arg(environment_id)
   AND user_hash = ANY (sqlc.arg(user_hashes)::bytea[]) AND expires_at > sqlc.arg(now) AND expires_at < sqlc.arg(renewed_before);

-- name: SweepUserData :execrows
-- Removes a batch of expired records. One that a writer holds is about to be
-- current again and is skipped.
DELETE FROM user_data
 WHERE user_data.organization_id = sqlc.arg(organization_id) AND user_data.expires_at <= sqlc.arg(now)
   AND (user_data.app_id, user_data.environment_id, user_data.user_hash, user_data.collection, user_data.key_hash) IN (
       SELECT d.app_id, d.environment_id, d.user_hash, d.collection, d.key_hash
         FROM user_data d
        WHERE d.organization_id = sqlc.arg(organization_id) AND d.expires_at <= sqlc.arg(now)
        ORDER BY d.expires_at
        LIMIT sqlc.arg(batch)
          FOR UPDATE SKIP LOCKED);

-- name: UserDataEnvironments :many
SELECT id FROM environments WHERE organization_id = $1 AND app_id = $2 ORDER BY id;

-- name: ExportUserData :many
-- Everything held about a person in an app, expired or not.
SELECT d.environment_id, d.key_id, d.user_hash, d.collection, d.key_hash, d.record, d.version, d.updated_at, d.expires_at
  FROM user_data d
 WHERE d.organization_id = sqlc.arg(organization_id) AND d.app_id = sqlc.arg(app_id)
   AND d.environment_id IN (SELECT e.id FROM environments e WHERE e.app_id = sqlc.arg(app_id))
   AND d.user_hash = ANY (sqlc.arg(user_hashes)::bytea[])
 ORDER BY d.environment_id, d.collection, d.key_hash
 LIMIT sqlc.arg(row_limit);

-- name: EraseUserData :execrows
DELETE FROM user_data d
 WHERE d.organization_id = sqlc.arg(organization_id) AND d.app_id = sqlc.arg(app_id)
   AND d.environment_id IN (SELECT e.id FROM environments e WHERE e.app_id = sqlc.arg(app_id))
   AND d.user_hash = ANY (sqlc.arg(user_hashes)::bytea[]);

-- name: InsertUserDataKey :execrows
-- Does nothing when the app has a current key.
INSERT INTO user_data_keys (id, organization_id, app_id, ciphertext, wrapped_key, wrapping_key_id)
VALUES ($1, $2, $3, $4, $5, $6)
ON CONFLICT (app_id) WHERE retired_at IS NULL DO NOTHING;

-- name: GetCurrentUserDataKey :one
SELECT * FROM user_data_keys WHERE organization_id = $1 AND app_id = $2 AND retired_at IS NULL;

-- name: GetUserDataKey :one
SELECT * FROM user_data_keys WHERE organization_id = $1 AND app_id = $2 AND id = $3;

-- name: ListUserDataKeys :many
-- The keys of an app, the first one first.
SELECT * FROM user_data_keys WHERE organization_id = $1 AND app_id = $2 ORDER BY created_at, id;

-- name: RetireUserDataKey :execrows
UPDATE user_data_keys SET retired_at = now() WHERE organization_id = $1 AND app_id = $2 AND retired_at IS NULL;
