-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- name: InsertShortCode :one
INSERT INTO short_codes (id, organization_id, code, country, description, created_by, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7)
RETURNING *;

-- name: LockShortCodeOrganization :exec
-- Serialises the registrations of one organisation, so that two at once
-- cannot both take the last place the limit allows.
SELECT pg_advisory_xact_lock(hashtextextended('plux.short_codes/' || sqlc.arg(organization_id)::text, 0));

-- name: CountShortCodes :one
SELECT count(*) FROM short_codes;

-- name: ListShortCodes :many
-- The codes the transaction may see, in the order they were registered.
SELECT * FROM short_codes
 WHERE id > sqlc.arg(after_id)::uuid AND (NOT sqlc.arg(only_proven)::boolean OR state = 'proven')
 ORDER BY id
 LIMIT sqlc.arg(page_size);

-- name: GetShortCode :one
SELECT * FROM short_codes WHERE id = $1;

-- name: LockShortCode :one
SELECT * FROM short_codes WHERE id = $1 FOR UPDATE;

-- name: ProveShortCode :one
UPDATE short_codes
   SET state = 'proven', proof = sqlc.arg(proof)::text, proof_reference = sqlc.arg(reference), proven_at = sqlc.arg(proven_at)
 WHERE id = $1 AND state = 'unproven'
RETURNING *;

-- name: DecideShortCode :one
UPDATE short_codes
   SET state = sqlc.arg(state), decision_note = sqlc.arg(note), decided_by = sqlc.arg(decided_by), decided_at = sqlc.arg(decided_at)
 WHERE id = $1 AND state = 'proven'
RETURNING *;

-- name: DeleteShortCode :one
DELETE FROM short_codes WHERE id = $1 RETURNING *;

-- name: PutShortCodeProof :exec
INSERT INTO short_code_proofs (short_code_id, organization_id, token_hash, expires_at, created_at)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (short_code_id) DO UPDATE
   SET token_hash = excluded.token_hash, expires_at = excluded.expires_at, attempts = 0, created_at = excluded.created_at;

-- name: LockShortCodeProof :one
SELECT * FROM short_code_proofs WHERE short_code_id = $1 FOR UPDATE;

-- name: CountShortCodeProofAttempt :exec
UPDATE short_code_proofs SET attempts = attempts + 1 WHERE short_code_id = $1;

-- name: DeleteShortCodeProof :exec
DELETE FROM short_code_proofs WHERE short_code_id = $1;

-- name: GetShortCodeRouteSet :one
SELECT * FROM short_code_route_sets WHERE short_code_id = $1;

-- name: PutShortCodeRouteSet :exec
INSERT INTO short_code_route_sets (short_code_id, organization_id, version, menu_title, updated_at, updated_by)
VALUES ($1, $2, $3, $4, $5, $6)
ON CONFLICT (short_code_id) DO UPDATE
   SET version = excluded.version, menu_title = excluded.menu_title, updated_at = excluded.updated_at, updated_by = excluded.updated_by;

-- name: ListShortCodeRoutes :many
-- The routes of a code with the key of each environment, for the
-- organisation that owns it.
SELECT r.*, e.key AS environment_key
  FROM short_code_routes r JOIN environments e ON e.id = r.environment_id
 WHERE r.short_code_id = $1
 ORDER BY r.kind, r.position, r.id;

-- name: DeleteShortCodeRoutes :exec
DELETE FROM short_code_routes WHERE short_code_id = $1;

-- name: InsertShortCodeRoute :exec
INSERT INTO short_code_routes (id, short_code_id, organization_id, kind, sub_code, position, app_id, environment_id, plugin_key, route, label, hidden)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12);

-- name: GetDialledShortCode :one
-- The code a dial means: the one its connection serves, or else one that no
-- connection serves yet, which tells a code without a provider from an
-- unknown one.
SELECT * FROM short_codes
 WHERE code = $1 AND state <> 'refused' AND (adapter_id = sqlc.arg(adapter_id)::uuid OR adapter_id IS NULL)
 ORDER BY adapter_id NULLS LAST, (state = 'active') DESC, id
 LIMIT 1;

-- name: ListDialledRoutes :many
-- What a code opens, without the apps in the trash and the hidden entries.
SELECT r.kind, r.sub_code, r.app_id, r.environment_id, r.plugin_key, r.route, r.label, a.name AS app_name
  FROM short_code_routes r JOIN apps a ON a.id = r.app_id
 WHERE r.short_code_id = $1 AND a.deleted_at IS NULL AND NOT r.hidden
 ORDER BY r.kind, r.position, r.id;

-- name: GetUssdSettings :one
SELECT * FROM ussd_settings WHERE app_id = $1 AND environment_id = $2;

-- name: InsertUssdSettings :one
INSERT INTO ussd_settings (app_id, environment_id, organization_id, version, paused, paused_message, updated_at, updated_by)
VALUES ($1, $2, $3, 1, $4, $5, $6, $7)
ON CONFLICT (app_id, environment_id) DO NOTHING
RETURNING *;

-- name: UpdateUssdSettings :one
UPDATE ussd_settings
   SET version = version + 1, paused = sqlc.arg(paused), paused_message = sqlc.arg(paused_message), updated_at = sqlc.arg(updated_at), updated_by = sqlc.arg(updated_by)
 WHERE app_id = $1 AND environment_id = $2 AND version = sqlc.arg(expected_version)
RETURNING *;

-- name: ListShortCodeEnvironments :many
-- The environments a code routes to; their manifests name it.
SELECT DISTINCT environment_id FROM short_code_routes WHERE short_code_id = $1 ORDER BY environment_id;

-- name: ListAppDialRoutes :many
-- What the active codes of the organisation open of one app in one
-- environment, for the manifest the app signs (USSD-036).
SELECT c.code, r.kind, r.sub_code, r.plugin_key, r.route
  FROM short_code_routes r JOIN short_codes c ON c.id = r.short_code_id
 WHERE c.state = 'active' AND r.app_id = $1 AND r.environment_id = $2 AND NOT r.hidden
 ORDER BY c.code, r.kind, r.sub_code, r.id;
