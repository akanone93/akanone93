-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- Metering, test numbers and dev events of text channels (CHN-030, USSD-038).

-- name: ClaimUsageBatch :execrows
INSERT INTO ussd_usage_batches (organization_id, id) VALUES ($1, $2)
ON CONFLICT (organization_id, id) DO NOTHING;

-- name: PurgeUsageBatches :exec
DELETE FROM ussd_usage_batches WHERE organization_id = $1 AND at < sqlc.arg(before)::timestamptz;

-- name: AddUsage :exec
INSERT INTO ussd_usage (organization_id, app_id, environment_id, channel, day, sessions, screens, pushes, sms_segments)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
ON CONFLICT (app_id, environment_id, channel, day) DO UPDATE
   SET sessions = ussd_usage.sessions + EXCLUDED.sessions, screens = ussd_usage.screens + EXCLUDED.screens,
       pushes = ussd_usage.pushes + EXCLUDED.pushes, sms_segments = ussd_usage.sms_segments + EXCLUDED.sms_segments;

-- name: ListUsage :many
SELECT u.*, e.key AS environment FROM ussd_usage u JOIN environments e ON e.id = u.environment_id
 WHERE u.organization_id = $1
   AND (sqlc.narg(app_id)::uuid IS NULL OR u.app_id = sqlc.narg(app_id)::uuid)
   AND u.day >= sqlc.arg(from_day)::date AND u.day <= sqlc.arg(to_day)::date
 ORDER BY u.day, u.app_id, e.key, u.channel
 LIMIT sqlc.arg(row_limit);

-- name: UpsertTestNumber :one
INSERT INTO ussd_test_numbers (id, organization_id, app_id, environment_id, number_hash, label, expires_at, created_by)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
ON CONFLICT (app_id, environment_id, number_hash) DO UPDATE
   SET label = EXCLUDED.label, expires_at = EXCLUDED.expires_at, created_by = EXCLUDED.created_by, created_at = now()
RETURNING id;

-- name: CountTestNumbers :one
SELECT count(*) FROM ussd_test_numbers WHERE app_id = $1 AND expires_at > sqlc.arg(now)::timestamptz AND number_hash <> $2;

-- name: ListTestNumbers :many
SELECT id, label, expires_at, created_by FROM ussd_test_numbers
 WHERE app_id = $1 AND environment_id = $2 AND expires_at > sqlc.arg(now)::timestamptz
 ORDER BY expires_at, id;

-- name: DeleteTestNumber :execrows
DELETE FROM ussd_test_numbers WHERE id = $1 AND app_id = $2 AND environment_id = $3;

-- name: PurgeTestNumbers :exec
DELETE FROM ussd_test_numbers WHERE organization_id = $1 AND expires_at < now();

-- name: ListTestNumberHashes :many
-- What the ussd role follows; the limit ussd.testNumbersPerApp bounds it.
SELECT number_hash, expires_at FROM ussd_test_numbers
 WHERE organization_id = $1 AND app_id = $2 AND environment_id = $3 AND expires_at > sqlc.arg(now)::timestamptz;

-- name: InsertDebugEvent :exec
INSERT INTO ussd_debug_events (organization_id, app_id, environment_id, at, event) VALUES ($1, $2, $3, $4, $5);

-- name: PurgeDebugEvents :exec
DELETE FROM ussd_debug_events WHERE organization_id = $1 AND at < sqlc.arg(before)::timestamptz;

-- name: ReadDebugEvents :many
SELECT sequence, event FROM ussd_debug_events
 WHERE app_id = $1 AND environment_id = $2 AND sequence > sqlc.arg(after)::bigint
 ORDER BY sequence
 LIMIT sqlc.arg(row_limit);
