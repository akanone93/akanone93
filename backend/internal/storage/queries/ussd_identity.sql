-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- name: GetUssdDelegate :one
SELECT * FROM ussd_delegates WHERE app_id = $1 AND environment_id = $2 AND purpose = $3;

-- name: LockUssdDelegate :one
SELECT * FROM ussd_delegates WHERE id = $1 FOR UPDATE;

-- name: GetUssdDelegateByID :one
-- The delegate for the one call that opens its secrets. It reads only what
-- the ussd scope may see.
SELECT id, organization_id, app_id, enabled, version FROM ussd_delegates WHERE id = $1;

-- name: InsertUssdDelegate :one
-- Answers no row when the app has a delegate of the purpose.
INSERT INTO ussd_delegates (id, organization_id, app_id, environment_id, purpose, transport, endpoint, function_name, server_roots,
                            client_certificate, region, enabled, created_at, updated_at, created_by, updated_by)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, sqlc.arg(at), sqlc.arg(at), sqlc.arg(by), sqlc.arg(by))
ON CONFLICT (app_id, environment_id, purpose) DO NOTHING
RETURNING *;

-- name: UpdateUssdDelegate :one
UPDATE ussd_delegates
   SET version = version + 1, transport = $2, endpoint = $3, function_name = $4, server_roots = $5, client_certificate = $6,
       region = $7, enabled = $8, updated_at = sqlc.arg(at), updated_by = sqlc.arg(by)
 WHERE id = $1
RETURNING *;

-- name: TouchUssdDelegate :exec
-- A change of the keys is a change of the delegate: whoever holds the
-- version before it reads it again.
UPDATE ussd_delegates SET version = version + 1, updated_at = sqlc.arg(at), updated_by = sqlc.arg(by) WHERE id = $1;

-- name: DeleteUssdDelegate :exec
DELETE FROM ussd_delegates WHERE id = $1;

-- name: PutUssdDelegateSecret :exec
INSERT INTO ussd_delegate_secrets (delegate_id, organization_id, name, ciphertext, wrapped_key, key_id)
VALUES ($1, $2, $3, $4, $5, $6)
ON CONFLICT (delegate_id, name) DO UPDATE
   SET ciphertext = excluded.ciphertext, wrapped_key = excluded.wrapped_key, key_id = excluded.key_id;

-- name: DeleteUssdDelegateSecrets :exec
DELETE FROM ussd_delegate_secrets WHERE delegate_id = $1;

-- name: ListUssdDelegateSecrets :many
-- The sealed secrets, for the one call that opens them.
SELECT * FROM ussd_delegate_secrets WHERE delegate_id = $1 ORDER BY name;

-- name: InsertInstitutionKey :one
INSERT INTO institution_keys (id, organization_id, delegate_id, key_use, key_id, public_key, not_before, created_at, created_by)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
RETURNING *;

-- name: GetInstitutionKey :one
SELECT * FROM institution_keys WHERE id = $1;

-- name: ListInstitutionKeys :many
SELECT * FROM institution_keys WHERE delegate_id = $1 ORDER BY key_use, not_before DESC, id DESC;

-- name: RetireInstitutionKey :one
UPDATE institution_keys SET retired_at = $2 WHERE id = $1 RETURNING *;

-- name: LockUssdExceptions :exec
-- Serialises the requests of one app, so that two at once cannot both take
-- the last place the limit allows.
SELECT pg_advisory_xact_lock(hashtextextended('plux.ussd_exceptions/' || sqlc.arg(app_id)::text, 0));

-- name: CountOpenUssdExceptions :one
SELECT count(*) FROM ussd_exceptions WHERE app_id = $1 AND state IN ('requested', 'active') AND expires_at > sqlc.arg(now);

-- name: InsertUssdException :one
INSERT INTO ussd_exceptions (id, organization_id, app_id, environment_id, channel, guards, factors, accept_unknown_sim_swap, reason,
                             expires_at, approval_request_id, requested_by, requested_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
RETURNING *;

-- name: GetUssdException :one
SELECT * FROM ussd_exceptions WHERE id = $1;

-- name: LockUssdException :one
SELECT * FROM ussd_exceptions WHERE id = $1 FOR UPDATE;

-- name: ListUssdExceptions :many
SELECT * FROM ussd_exceptions
 WHERE app_id = $1 AND environment_id = $2 AND id > sqlc.arg(after_id)::uuid
 ORDER BY id
 LIMIT sqlc.arg(page_size);

-- name: ListOpenUssdExceptions :many
-- What the job that activates and ends exceptions looks at.
SELECT * FROM ussd_exceptions
 WHERE organization_id = $1 AND state IN ('requested', 'active') AND id > sqlc.arg(after_id)::uuid
 ORDER BY id
 LIMIT sqlc.arg(page_size);

-- name: ActivateUssdException :one
UPDATE ussd_exceptions SET state = 'active', approved_by = $2, approved_at = $3, version = version + 1
 WHERE id = $1 AND state = 'requested'
RETURNING *;

-- name: EndUssdException :one
UPDATE ussd_exceptions
   SET state = sqlc.arg(state)::text, ended_by = $2, ended_reason = $3, ended_at = $4, version = version + 1
 WHERE id = $1 AND state IN ('requested', 'active')
RETURNING *;

-- name: ListUssdRiskLimits :many
SELECT * FROM ussd_risk_limits WHERE app_id = $1 AND environment_id = $2 ORDER BY operation NULLS FIRST;

-- name: InsertUssdRiskLimit :one
-- Answers no row when the operation has one.
INSERT INTO ussd_risk_limits (id, organization_id, app_id, environment_id, operation, currency, max_amount, max_per_day, reduced_amount,
                              reduced_per_day, updated_at, updated_by)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
ON CONFLICT ON CONSTRAINT ussd_risk_limits_one DO NOTHING
RETURNING *;

-- name: UpdateUssdRiskLimit :one
UPDATE ussd_risk_limits
   SET version = version + 1, currency = $4, max_amount = $5, max_per_day = $6, reduced_amount = $7, reduced_per_day = $8,
       updated_at = $9, updated_by = $10
 WHERE app_id = $1 AND environment_id = $2 AND operation IS NOT DISTINCT FROM $3 AND version = sqlc.arg(expected_version)
RETURNING *;

-- name: DeleteUssdRiskLimit :execrows
DELETE FROM ussd_risk_limits
 WHERE app_id = $1 AND environment_id = $2 AND operation IS NOT DISTINCT FROM $3 AND version = sqlc.arg(expected_version);

-- name: ReadUssdDelegates :many
-- The delegates in service, as the ussd role reads them.
SELECT id, organization_id, app_id, environment_id, purpose, transport, endpoint, function_name, server_roots, client_certificate, region, version
  FROM ussd_delegates
 WHERE app_id = $1 AND environment_id = $2 AND enabled;

-- name: ReadInstitutionKeys :many
-- The keys that are not retired yet, the newest first.
SELECT delegate_id, key_use, key_id, public_key, not_before, retired_at
  FROM institution_keys
 WHERE delegate_id = ANY (sqlc.arg(delegate_ids)::uuid[]) AND (retired_at IS NULL OR retired_at > sqlc.arg(now))
 ORDER BY not_before DESC, id DESC;

-- name: ReadUssdExceptions :many
SELECT id, channel, guards, factors, accept_unknown_sim_swap, expires_at
  FROM ussd_exceptions
 WHERE app_id = $1 AND environment_id = $2 AND state = 'active' AND expires_at > sqlc.arg(now)
 ORDER BY id;

-- name: ReadUssdRiskLimits :many
SELECT operation, currency, max_amount, max_per_day, reduced_amount, reduced_per_day
  FROM ussd_risk_limits
 WHERE app_id = $1 AND environment_id = $2;
