-- name: ListManifestsOfEnvironment :many
-- Every manifest signed for an environment after one, and again those of
-- the last two minutes: two transactions may commit in another order than
-- their identifiers.
SELECT m.id, m.release_sequence, m.signed, m.signatures, m.issued_at, c.key AS channel_key
  FROM manifests m JOIN channels c ON c.id = m.channel_id
 WHERE c.environment_id = sqlc.arg(environment_id)
   AND (m.id > sqlc.arg(after_id)::uuid OR m.issued_at > sqlc.arg(repeat_from)::timestamptz)
 ORDER BY m.id
 LIMIT sqlc.arg(page_size);

-- name: ListNewestSignedControls :many
SELECT DISTINCT ON (c.id) c.key AS channel_key, d.version, d.signed
  FROM control_documents d JOIN channels c ON c.id = d.channel_id
 WHERE c.environment_id = $1 AND d.signed IS NOT NULL
 ORDER BY c.id, d.version DESC;

-- name: InsertStopKey :one
INSERT INTO stop_keys (id, organization_id, environment_id, name, public_key)
VALUES ($1, $2, $3, $4, $5) RETURNING *;

-- name: ListStopKeys :many
SELECT * FROM stop_keys WHERE environment_id = $1 ORDER BY id;

-- name: GetStopKeyForUpdate :one
SELECT * FROM stop_keys WHERE id = $1 AND environment_id = $2 FOR UPDATE;

-- name: DeleteStopKey :execrows
DELETE FROM stop_keys WHERE id = $1 AND environment_id = $2;

-- name: SetStopKeyLastOrder :exec
UPDATE stop_keys SET last_order_at = $2 WHERE id = $1;

-- name: AddSigningKeyUse :exec
INSERT INTO signing_key_use (minute, key_id, kind, uses)
VALUES (date_trunc('minute', now()), $1, $2, $3)
ON CONFLICT (minute, key_id, kind) DO UPDATE SET uses = signing_key_use.uses + EXCLUDED.uses;

-- name: SumSigningKeyUse :many
SELECT key_id, kind, sum(uses)::bigint AS uses FROM signing_key_use
 WHERE minute >= sqlc.arg(from_time) AND minute < sqlc.arg(until_time)
 GROUP BY key_id, kind ORDER BY key_id, kind;

-- name: LatestSigningKeyUseRecord :one
SELECT * FROM signing_key_use_records ORDER BY sequence DESC LIMIT 1;

-- name: InsertSigningKeyUseRecord :execrows
INSERT INTO signing_key_use_records (sequence, until_time, signed, signature, key_id)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT (sequence) DO NOTHING;

-- name: ListSigningKeyUseRecords :many
SELECT * FROM signing_key_use_records WHERE sequence > $1 ORDER BY sequence LIMIT $2;

-- name: PurgeSigningKeyUse :exec
DELETE FROM signing_key_use WHERE minute < $1;

-- name: PurgeSigningKeyUseRecords :exec
DELETE FROM signing_key_use_records WHERE until_time < $1;
