-- name: LockAuditChain :exec
-- Serialises appends to one chain for the rest of the transaction, so
-- two writers cannot both extend the same entry (SEC-140).
SELECT pg_advisory_xact_lock(hashtextextended('plux.audit:' || coalesce(sqlc.narg(organization_id)::uuid::text, 'installation'), 0));

-- name: LastAuditEntry :one
SELECT * FROM audit_log
 WHERE organization_id IS NOT DISTINCT FROM sqlc.narg(organization_id)::uuid
 ORDER BY sequence DESC
 LIMIT 1;

-- What the next entry extends. The ussd role may read these columns only
-- (DEP-063).
-- name: LastAuditLink :one
SELECT sequence, entry_hash FROM audit_log
 WHERE organization_id IS NOT DISTINCT FROM sqlc.narg(organization_id)::uuid
 ORDER BY sequence DESC
 LIMIT 1;

-- name: AppendAuditEntry :exec
INSERT INTO audit_log (
    id, organization_id, sequence, occurred_at, actor_kind, actor_id, actor_display,
    action, target_kind, target_id, source_ip, user_agent, request_id,
    before_hash, after_hash, previous_hash, entry_hash, detail)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18);

-- name: ListAuditEntries :many
SELECT * FROM audit_log
 WHERE organization_id IS NOT DISTINCT FROM sqlc.narg(organization_id)::uuid
   AND sequence > sqlc.arg(after_sequence)
 ORDER BY sequence
 LIMIT sqlc.arg(page_size);

-- name: ListAuditEntriesNewestFirst :many
-- The same chain newest first, before a sequence number; the unique
-- (organization_id, sequence) index serves it backwards.
SELECT * FROM audit_log
 WHERE organization_id IS NOT DISTINCT FROM sqlc.narg(organization_id)::uuid
   AND sequence < sqlc.arg(before_sequence)
 ORDER BY sequence DESC
 LIMIT sqlc.arg(page_size);

-- name: GetAuditEntry :one
SELECT * FROM audit_log
 WHERE organization_id IS NOT DISTINCT FROM sqlc.narg(organization_id)::uuid
   AND sequence = $1;

-- name: InsertAuditCheckpoint :execrows
-- A second worker signing the same point changes nothing (SEC-141).
INSERT INTO audit_checkpoints (
    id, organization_id, sequence, entry_hash, key_id, algorithm, signature, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
ON CONFLICT (organization_id, sequence) DO NOTHING;

-- name: LatestAuditCheckpoint :one
SELECT * FROM audit_checkpoints
 WHERE organization_id = $1
 ORDER BY sequence DESC
 LIMIT 1;

-- name: ListAuditCheckpoints :many
SELECT * FROM audit_checkpoints
 WHERE organization_id = sqlc.arg(organization_id)
   AND sequence > sqlc.arg(after_sequence)
 ORDER BY sequence
 LIMIT sqlc.arg(page_size);
