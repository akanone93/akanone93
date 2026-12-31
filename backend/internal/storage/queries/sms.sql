-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- name: GetSmsSettings :one
SELECT * FROM sms_settings WHERE app_id = $1 AND environment_id = $2;

-- name: InsertSmsSettings :one
-- The first settings of an app in an environment; no row when somebody else
-- was faster.
INSERT INTO sms_settings (app_id, environment_id, organization_id, adapter_id, sender, disabled_templates, updated_at, updated_by, from_devices)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
ON CONFLICT (app_id, environment_id) DO NOTHING
RETURNING *;

-- name: UpdateSmsSettings :one
UPDATE sms_settings
   SET adapter_id = $3, sender = $4, disabled_templates = $5, version = version + 1, updated_at = $6, updated_by = $7,
       from_devices = sqlc.arg(from_devices)
 WHERE app_id = $1 AND environment_id = $2 AND version = sqlc.arg(expected_version)
RETURNING *;

-- name: LockSmsNumber :exec
-- Serialises the messages of an app to one number, so that two at once
-- neither pass the daily limit together nor store a repeated one twice.
SELECT pg_advisory_xact_lock(hashtextextended('plux.sms/' || sqlc.arg(app_id)::uuid::text || '/' || encode(sqlc.arg(number_hash)::bytea, 'hex'), 0));

-- name: FindSmsMessage :one
SELECT id FROM sms_messages WHERE app_id = $1 AND number_hash = $2 AND idempotency_key = $3;

-- name: CountSmsToNumber :one
SELECT count(*) FROM sms_messages WHERE app_id = $1 AND number_hash = $2 AND created_at > sqlc.arg(since);

-- name: InsertSmsMessage :exec
INSERT INTO sms_messages (id, organization_id, app_id, environment_id, plugin, template, channel, adapter_id, segments,
                          number_hash, sealed, key_id, next_attempt_at, expires_at, idempotency_key, created_at, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, sqlc.arg(at), $13, $14, sqlc.arg(at), sqlc.arg(at));

-- name: ClaimSmsMessages :many
-- Takes due messages for one sender. The lease ends at next_attempt_at: a
-- message that is still being sent then belongs to a sender that died.
-- The due ones are chosen once: a plan that runs a locking subquery again for
-- each row would take more than the batch.
WITH due AS MATERIALIZED (
    SELECT s.id FROM sms_messages s
     WHERE s.state = 'queued' AND s.next_attempt_at <= sqlc.arg(at) AND s.expires_at > sqlc.arg(at)
     ORDER BY s.next_attempt_at, s.id
     LIMIT sqlc.arg(batch_size)
     FOR UPDATE SKIP LOCKED
)
UPDATE sms_messages m
   SET state = 'sending', attempts = m.attempts + 1, next_attempt_at = sqlc.arg(lease_until), updated_at = sqlc.arg(at)
  FROM due
 WHERE m.id = due.id
RETURNING m.*;

-- name: MarkSmsSent :execrows
-- Records the hand-over to the operator and forgets the body with it. The
-- attempt says that no other sender has taken the message since.
UPDATE sms_messages
   SET state = 'sent', sealed = NULL, reason = '', provider_id = $2, updated_at = sqlc.arg(at)
 WHERE id = $1 AND state = 'sending' AND attempts = sqlc.arg(attempt);

-- name: MarkSmsFailed :execrows
UPDATE sms_messages
   SET state = 'failed', sealed = NULL, reason = $2, updated_at = sqlc.arg(at)
 WHERE id = $1 AND state = 'sending' AND attempts = sqlc.arg(attempt);

-- name: RequeueSms :execrows
UPDATE sms_messages
   SET state = 'queued', reason = $2, next_attempt_at = sqlc.arg(due), updated_at = sqlc.arg(at)
 WHERE id = $1 AND state = 'sending' AND attempts = sqlc.arg(attempt);

-- name: ExpireSms :execrows
-- Ends the wait of messages nobody could hand over in time. One that is being
-- sent is left alone while its sender lives.
UPDATE sms_messages SET state = 'expired', sealed = NULL, updated_at = sqlc.arg(at)
 WHERE expires_at <= sqlc.arg(at) AND (state = 'queued' OR (state = 'sending' AND next_attempt_at <= sqlc.arg(at)));

-- name: ListAbandonedSms :many
-- Messages whose sender died while it sent them.
SELECT id, adapter_id, attempts FROM sms_messages
 WHERE state = 'sending' AND next_attempt_at <= sqlc.arg(at)
 ORDER BY next_attempt_at, id
 LIMIT sqlc.arg(batch_size)
 FOR UPDATE SKIP LOCKED;

-- name: FindReportedSms :one
-- The message a delivery report names. An operator may use an ID again, and
-- then the newest message is meant.
SELECT id, state FROM sms_messages
 WHERE adapter_id = $1 AND provider_id = $2 AND provider_id <> ''
 ORDER BY created_at DESC, id DESC
 LIMIT 1
 FOR UPDATE;

-- name: RecordSmsReport :exec
-- A final state stays, whatever arrives after it.
UPDATE sms_messages SET state = $2, reason = $3, updated_at = sqlc.arg(at) WHERE id = $1 AND state = 'sent';

-- name: ListSmsMessages :many
SELECT id, plugin, template, channel, state, reason, segments, created_at, updated_at FROM sms_messages
 WHERE app_id = $1 AND environment_id = $2 AND id < sqlc.arg(before_id)::uuid
 ORDER BY id DESC
 LIMIT sqlc.arg(page_size);

-- name: ListSmsApps :many
SELECT DISTINCT app_id FROM sms_messages;

-- name: PurgeSms :execrows
DELETE FROM sms_messages WHERE id IN (
    SELECT s.id FROM sms_messages s
     WHERE s.app_id = $1 AND s.state NOT IN ('queued', 'sending') AND s.created_at < sqlc.arg(cutoff)
     ORDER BY s.created_at
     LIMIT sqlc.arg(batch_size));

-- name: ListSmsSenderApps :many
-- The apps that may send, for a sender to have their keys made.
SELECT DISTINCT organization_id, app_id FROM sms_settings WHERE adapter_id IS NOT NULL;

-- name: FindSmsVersion :one
-- The version of a plugin that a device runs, with the app's own of the same
-- release. It must be in a release a channel of the environment serves, or in
-- the one the device reports, if that was ever delivered to its environment.
SELECT v.bundle_sha256 AS plugin_bundle, a.bundle_sha256 AS app_bundle, a.source_snapshot_id AS app_source
  FROM releases r
  JOIN release_versions rv ON rv.release_id = r.id
  JOIN plugin_versions v ON v.id = rv.plugin_version_id AND v.plugin_key = sqlc.arg(plugin_key) AND v.version = sqlc.arg(plugin_version)
  JOIN plugin_versions a ON a.id = r.app_version_id
 WHERE r.app_id = sqlc.arg(app_id)
   AND (EXISTS (SELECT 1 FROM channels c WHERE c.environment_id = sqlc.arg(environment_id) AND c.release_sequence = r.sequence)
        OR (EXISTS (SELECT 1 FROM devices d
                     WHERE d.id = sqlc.arg(device_id) AND d.environment_id = sqlc.arg(environment_id) AND d.installed_sequence = r.sequence)
            AND EXISTS (SELECT 1 FROM release_environments e
                         WHERE e.release_id = r.id AND e.environment_id = sqlc.arg(environment_id) AND e.delivered)))
 ORDER BY r.sequence DESC
 LIMIT 1;

-- name: LiveSmsRelease :one
-- The newest release a channel of the environment serves.
SELECT r.* FROM releases r
 WHERE r.app_id = $1
   AND EXISTS (SELECT 1 FROM channels c WHERE c.environment_id = $2 AND c.release_sequence = r.sequence)
 ORDER BY r.sequence DESC
 LIMIT 1;
