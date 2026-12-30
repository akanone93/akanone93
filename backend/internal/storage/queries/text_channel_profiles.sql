-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- What people chose on text channels (USSD-018, CHN-021).

-- name: GetTextChannelProfile :one
SELECT locale, consent, updated_at
  FROM text_channel_profiles
 WHERE organization_id = $1 AND app_id = $2 AND environment_id = $3 AND channel = $4 AND person_hash = $5;

-- name: PutTextChannelProfile :exec
-- A person the institution does not know this time keeps the identity it gave
-- them before.
INSERT INTO text_channel_profiles (organization_id, app_id, environment_id, channel, person_hash, user_hash, locale, consent, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
ON CONFLICT (app_id, environment_id, channel, person_hash) DO UPDATE
   SET user_hash = coalesce(excluded.user_hash, text_channel_profiles.user_hash), locale = excluded.locale,
       consent = excluded.consent, updated_at = excluded.updated_at;

-- name: RenewTextChannelProfile :exec
-- Keeps the profile of a person who uses the app.
UPDATE text_channel_profiles
   SET updated_at = sqlc.arg(updated_at)
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id) AND environment_id = sqlc.arg(environment_id)
   AND channel = sqlc.arg(channel) AND person_hash = sqlc.arg(person_hash);

-- name: ListTextChannelProfileApps :many
SELECT DISTINCT app_id FROM text_channel_profiles WHERE organization_id = $1 ORDER BY app_id;

-- name: PurgeTextChannelProfiles :execrows
-- The due rows are chosen once: a plan that runs a locking subquery again for
-- each row would take more than the batch.
WITH due AS MATERIALIZED (
    SELECT d.environment_id, d.channel, d.person_hash
      FROM text_channel_profiles d
     WHERE d.organization_id = sqlc.arg(organization_id) AND d.app_id = sqlc.arg(app_id) AND d.updated_at < sqlc.arg(before)
     ORDER BY d.updated_at
     LIMIT sqlc.arg(batch)
       FOR UPDATE SKIP LOCKED
)
DELETE FROM text_channel_profiles p
 USING due
 WHERE p.organization_id = sqlc.arg(organization_id) AND p.app_id = sqlc.arg(app_id)
   AND p.environment_id = due.environment_id AND p.channel = due.channel AND p.person_hash = due.person_hash;

-- name: ListTextChannelProfileNumbers :many
-- The hashes of the numbers a person was seen with, by the hashes of the
-- institution's identity for them.
SELECT DISTINCT person_hash
  FROM text_channel_profiles
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id) AND user_hash = ANY (sqlc.arg(user_hashes)::bytea[])
 ORDER BY person_hash;

-- name: ExportTextChannelProfiles :many
-- What is held about a person, by the hashes of their identity or by the
-- hash of their number.
SELECT environment_id, channel, locale, consent, updated_at
  FROM text_channel_profiles
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id)
   AND (user_hash = ANY (sqlc.arg(user_hashes)::bytea[]) OR person_hash = ANY (sqlc.arg(person_hashes)::text[]))
 ORDER BY environment_id, channel, person_hash
 LIMIT sqlc.arg(row_limit);

-- name: EraseTextChannelProfiles :execrows
DELETE FROM text_channel_profiles
 WHERE organization_id = sqlc.arg(organization_id) AND app_id = sqlc.arg(app_id)
   AND (user_hash = ANY (sqlc.arg(user_hashes)::bytea[]) OR person_hash = ANY (sqlc.arg(person_hashes)::text[]));
