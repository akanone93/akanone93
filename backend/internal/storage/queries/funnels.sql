-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- Funnel definitions (ANL-020).

-- name: InsertFunnel :one
INSERT INTO funnels (id, organization_id, app_id, name, steps, environment_id, created_by, created_at, updated_by, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $7, $8)
RETURNING *;

-- name: GetFunnel :one
SELECT * FROM funnels WHERE id = $1 AND organization_id = $2;

-- name: DeleteFunnel :one
DELETE FROM funnels WHERE id = $1 AND organization_id = $2 RETURNING *;

-- name: CountFunnels :one
SELECT count(*) FROM funnels WHERE organization_id = $1;

-- name: ListFunnels :many
SELECT * FROM funnels
 WHERE organization_id = $1 AND (sqlc.arg(app_id)::uuid IS NULL OR app_id = sqlc.arg(app_id)::uuid)
 ORDER BY app_id, name
 LIMIT sqlc.arg(row_limit);

-- name: ListActiveAppIDs :many
SELECT id FROM apps
 WHERE organization_id = $1 AND deleted_at IS NULL AND archived_at IS NULL
 ORDER BY key, id
 LIMIT sqlc.arg(row_limit);

-- The events a funnel result reads (ANL-020): those of the funnel's steps and
-- the session starts that bound sessions, of one app and optionally one
-- environment, in a half-open time range, in the order they happened.
-- name: ListFunnelEvents :many
SELECT e.subject::text AS subject, e.name
  FROM analytics_all_events e
 WHERE e.organization_id = $1 AND e.app_id = $2
   AND e.subject <> ''
   AND (sqlc.narg(environment_id)::uuid IS NULL OR e.environment_id = sqlc.narg(environment_id)::uuid)
   AND (sqlc.arg(channel)::text = '' OR e.channel = sqlc.arg(channel)::text)
   AND e.time >= sqlc.arg(from_time)::timestamptz AND e.time < sqlc.arg(to_time)::timestamptz
   AND e.name = ANY(sqlc.arg(names)::text[])
 ORDER BY e.time, e.id
 LIMIT sqlc.arg(row_limit);
