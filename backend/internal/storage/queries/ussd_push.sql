-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- name: GetUssdPushSettings :one
SELECT * FROM ussd_push_settings WHERE app_id = $1 AND environment_id = $2;

-- name: InsertUssdPushSettings :one
-- The first settings of an app in an environment; no row when somebody else
-- was faster.
INSERT INTO ussd_push_settings (app_id, environment_id, organization_id, confirmation, server_prompt, pin_in_push, registered_name,
                                quiet_start, quiet_end, time_zone, updated_at, updated_by)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
ON CONFLICT (app_id, environment_id) DO NOTHING
RETURNING *;

-- name: UpdateUssdPushSettings :one
UPDATE ussd_push_settings
   SET confirmation = $3, server_prompt = $4, pin_in_push = $5, registered_name = $6, quiet_start = $7, quiet_end = $8, time_zone = $9,
       version = version + 1, updated_at = $10, updated_by = $11
 WHERE app_id = $1 AND environment_id = $2 AND version = sqlc.arg(expected_version)
RETURNING *;

-- name: RecordUssdPushAction :exec
-- Remembers when a person did something. An older word changes nothing.
INSERT INTO ussd_push_actions (app_id, environment_id, organization_id, number_hash, acted_at)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (app_id, environment_id, number_hash) DO UPDATE
   SET acted_at = greatest(ussd_push_actions.acted_at, excluded.acted_at);

-- name: GetUssdPushAction :one
SELECT acted_at FROM ussd_push_actions WHERE app_id = $1 AND environment_id = $2 AND number_hash = $3;

-- name: LockUssdPushNumber :exec
-- Serialises the pushes of an app to one number, so that two at once neither
-- pass the daily limit together nor store a repeated one twice.
SELECT pg_advisory_xact_lock(hashtextextended('plux.ussd_push/' || sqlc.arg(app_id)::uuid::text || '/' || encode(sqlc.arg(number_hash)::bytea, 'hex'), 0));

-- name: FindUssdPush :one
SELECT id, push_use, plugin, page, (pin_until IS NOT NULL)::boolean AS with_pin FROM ussd_pushes
 WHERE app_id = $1 AND environment_id = $2 AND number_hash = $3 AND idempotency_key = $4;

-- name: CountUssdPushesToNumber :one
SELECT count(*) FROM ussd_pushes WHERE app_id = $1 AND number_hash = $2 AND created_at > sqlc.arg(since);

-- name: ListUssdPushCodes :many
-- The active codes that open an app in an environment, each with the
-- connection that serves it. A code of the app's own comes before a shared
-- one, and that before one whose sub-code leads to the app.
SELECT c.code, c.country, a.id AS adapter_id, a.profile
  FROM short_code_routes r
  JOIN short_codes c ON c.id = r.short_code_id
  JOIN ussd_adapters a ON a.id = c.adapter_id
 WHERE r.app_id = $1 AND r.environment_id = $2 AND c.state = 'active' AND a.enabled AND NOT r.hidden
 ORDER BY array_position(ARRAY['root', 'menu', 'sub'], r.kind), c.code, c.id, r.id;

-- name: InsertUssdPush :exec
INSERT INTO ussd_pushes (id, organization_id, app_id, environment_id, push_use, plugin, page, pin_until, adapter_id, short_code,
                         number_hash, sealed, key_id, next_attempt_at, expires_at, idempotency_key, created_at, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, sqlc.arg(at), $14, $15, sqlc.arg(at), sqlc.arg(at));

-- name: ClaimUssdPushes :many
-- Takes due pushes for one sender. The lease ends at next_attempt_at: a push
-- that is still being sent then belongs to a sender that died.
-- The due ones are chosen once: a plan that runs a locking subquery again for
-- each row would take more than the batch.
WITH due AS MATERIALIZED (
    SELECT s.id FROM ussd_pushes s
     WHERE s.state = 'queued' AND s.next_attempt_at <= sqlc.arg(at) AND s.expires_at > sqlc.arg(at)
     ORDER BY s.next_attempt_at, s.id
     LIMIT sqlc.arg(batch_size)
     FOR UPDATE SKIP LOCKED
)
UPDATE ussd_pushes p
   SET state = 'sending', attempts = p.attempts + 1, next_attempt_at = sqlc.arg(lease_until), updated_at = sqlc.arg(at)
  FROM due
 WHERE p.id = due.id
RETURNING p.*;

-- name: EndUssdPush :execrows
-- Ends the wait of a push and forgets the number with it. The attempt says
-- that no other sender has settled it since.
UPDATE ussd_pushes
   SET state = sqlc.arg(state)::text, sealed = NULL, reason = $2, updated_at = sqlc.arg(at)
 WHERE id = $1 AND state = 'sending' AND attempts = sqlc.arg(attempt);

-- name: RequeueUssdPush :execrows
UPDATE ussd_pushes
   SET state = 'queued', reason = $2, next_attempt_at = sqlc.arg(due), updated_at = sqlc.arg(at)
 WHERE id = $1 AND state = 'sending' AND attempts = sqlc.arg(attempt);

-- name: SettleUssdPushes :execrows
-- Ends what nobody will send any more: a push that waited too long, and one
-- whose sender died. The latter may have been shown, so it is not repeated.
UPDATE ussd_pushes
   SET state = CASE state WHEN 'queued' THEN 'expired' ELSE 'failed' END,
       reason = CASE state WHEN 'queued' THEN reason ELSE 'unclear' END,
       sealed = NULL, updated_at = sqlc.arg(at)
 WHERE (state = 'queued' AND expires_at <= sqlc.arg(at)) OR (state = 'sending' AND next_attempt_at <= sqlc.arg(at));

-- name: ListUssdPushes :many
SELECT id, push_use, plugin, page, (pin_until IS NOT NULL)::boolean AS with_pin, state, reason, created_at, updated_at FROM ussd_pushes
 WHERE app_id = $1 AND environment_id = $2 AND id < sqlc.arg(before_id)::uuid
 ORDER BY id DESC
 LIMIT sqlc.arg(page_size);

-- name: ListUssdPushSenderApps :many
-- The apps that may push, for a sender to have their keys made.
SELECT DISTINCT organization_id, app_id FROM ussd_push_settings WHERE confirmation OR server_prompt;

-- name: ListUssdPushApps :many
SELECT DISTINCT app_id FROM ussd_pushes;

-- name: PurgeUssdPushes :execrows
DELETE FROM ussd_pushes WHERE id IN (
    SELECT s.id FROM ussd_pushes s
     WHERE s.app_id = $1 AND s.state NOT IN ('queued', 'sending') AND s.created_at < sqlc.arg(cutoff)
     ORDER BY s.created_at
     LIMIT sqlc.arg(batch_size));

-- name: PurgeUssdPushActions :exec
DELETE FROM ussd_push_actions WHERE acted_at < sqlc.arg(cutoff);
