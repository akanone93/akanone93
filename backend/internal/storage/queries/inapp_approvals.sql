-- Approvals of USSD actions in the registered app (USSD-028).

-- name: NoteInAppAsked :exec
-- Notes that an app asks for approvals. The row is written once in a while
-- only, so that the sessions of an app do not wait for each other.
INSERT INTO inapp_approval_apps (app_id, environment_id, organization_id, asked_at)
SELECT sqlc.arg(app_id)::uuid, sqlc.arg(environment_id)::uuid, sqlc.arg(organization_id)::uuid, sqlc.arg(asked_at)::timestamptz
 WHERE NOT EXISTS (
       SELECT 1 FROM inapp_approval_apps x
        WHERE x.app_id = sqlc.arg(app_id)::uuid AND x.environment_id = sqlc.arg(environment_id)::uuid
          AND x.asked_at > sqlc.arg(noted_since)::timestamptz)
ON CONFLICT (app_id, environment_id) DO UPDATE SET asked_at = excluded.asked_at;

-- name: InAppUse :one
-- Whether an app is served on a text channel, and whether it asked for an
-- approval since a time.
SELECT EXISTS (SELECT 1 FROM text_channel_keys k WHERE k.app_id = sqlc.arg(app_id)::uuid) AS served,
       EXISTS (SELECT 1 FROM inapp_approval_apps x
                WHERE x.app_id = sqlc.arg(app_id)::uuid AND x.environment_id = sqlc.arg(environment_id)::uuid
                  AND x.asked_at > sqlc.arg(since)::timestamptz) AS asked;

-- name: SpendInAppApproval :one
-- Uses an approval up. Of two calls at once one finds it. That of a device
-- revoked since counts no more.
DELETE FROM inapp_approvals a
 WHERE a.app_id = sqlc.arg(app_id) AND a.environment_id = sqlc.arg(environment_id) AND a.person_hash = sqlc.arg(person_hash)
   AND a.action_hash = sqlc.arg(action_hash) AND a.state = 'approved' AND a.expires_at > sqlc.arg(now)::timestamptz
   AND EXISTS (SELECT 1 FROM devices d WHERE d.id = a.device_id AND d.revoked_at IS NULL)
RETURNING a.id;

-- name: PutInAppApproval :one
-- Opens a request in the place of the one the person has. The same action is
-- not asked again before its request has ended, also when it was declined, and
-- then nothing is returned.
INSERT INTO inapp_approvals AS a (id, organization_id, app_id, environment_id, person_hash, action_hash, data_source, operation,
                                  sealed, challenge, created_at, expires_at)
VALUES (sqlc.arg(id), sqlc.arg(organization_id), sqlc.arg(app_id), sqlc.arg(environment_id), sqlc.arg(person_hash), sqlc.arg(action_hash),
        sqlc.arg(data_source), sqlc.arg(operation), sqlc.arg(sealed), sqlc.arg(challenge),
        sqlc.arg(now), sqlc.arg(expires_at))
ON CONFLICT (app_id, environment_id, person_hash) DO UPDATE
   SET id = excluded.id, action_hash = excluded.action_hash, data_source = excluded.data_source, operation = excluded.operation,
       sealed = excluded.sealed, challenge = excluded.challenge, state = 'open', device_id = NULL,
       created_at = excluded.created_at, expires_at = excluded.expires_at
 WHERE a.action_hash <> excluded.action_hash OR a.expires_at <= excluded.created_at
RETURNING a.id;

-- name: ClaimInAppNotification :execrows
-- Takes the one notification a person gets in the lifetime of a request,
-- whatever the number of requests.
UPDATE inapp_approvals SET notified_at = sqlc.arg(now)::timestamptz
 WHERE id = $1 AND (notified_at IS NULL OR notified_at <= sqlc.arg(notified_since)::timestamptz);

-- name: GetInAppDevice :one
-- What decides whether a device may see and answer a request.
SELECT d.app_id, d.environment_id, d.assurance_level, (d.revoked_at IS NOT NULL)::boolean AS revoked,
       (k.device_id IS NOT NULL)::boolean AS enrolled, u.person_hash, u.proven_until
  FROM devices d
  LEFT JOIN device_sca_keys k ON k.device_id = d.id
  LEFT JOIN device_end_users u ON u.device_id = d.id
 WHERE d.id = $1;

-- name: OpenInAppApproval :one
SELECT * FROM inapp_approvals
 WHERE app_id = $1 AND environment_id = $2 AND person_hash = $3 AND state = 'open' AND expires_at > sqlc.arg(now)::timestamptz;

-- name: AnswerInAppApproval :one
-- Records the one answer of a request that is still open.
UPDATE inapp_approvals SET state = sqlc.arg(state), device_id = sqlc.arg(device_id)::uuid
 WHERE id = sqlc.arg(id) AND app_id = sqlc.arg(app_id) AND environment_id = sqlc.arg(environment_id) AND person_hash = sqlc.arg(person_hash)
   AND state = 'open' AND expires_at > sqlc.arg(now)::timestamptz
RETURNING id;

-- name: PutDeviceEndUser :exec
INSERT INTO device_end_users (device_id, organization_id, app_id, environment_id, person_hash, proven_until)
VALUES ($1, $2, $3, $4, $5, $6)
ON CONFLICT (device_id) DO UPDATE SET person_hash = excluded.person_hash, proven_until = excluded.proven_until;

-- name: DeleteDeviceEndUser :execrows
DELETE FROM device_end_users WHERE device_id = $1;

-- name: ListInAppDevices :many
-- The devices a person can answer on, the last one they used first.
SELECT u.device_id
  FROM device_end_users u
  JOIN devices d ON d.id = u.device_id
  JOIN device_sca_keys k ON k.device_id = u.device_id
 WHERE u.app_id = $1 AND u.environment_id = $2 AND u.person_hash = $3
   AND d.revoked_at IS NULL AND d.assurance_level = ANY (sqlc.arg(levels)::text[])
 ORDER BY u.proven_until DESC, u.device_id
 LIMIT sqlc.arg(most);

-- name: PurgeInAppApprovals :execrows
DELETE FROM inapp_approvals WHERE organization_id = $1 AND expires_at <= sqlc.arg(now)::timestamptz;

-- name: ListInAppApps :many
SELECT DISTINCT app_id FROM inapp_approval_apps WHERE organization_id = $1 ORDER BY app_id;

-- name: PurgeDeviceEndUsers :execrows
DELETE FROM device_end_users WHERE app_id = $1 AND proven_until < sqlc.arg(before)::timestamptz;

-- name: PurgeInAppApps :exec
-- Forgets an app that asks no more, once nothing of its people is left.
DELETE FROM inapp_approval_apps x
 WHERE x.app_id = $1 AND x.asked_at < sqlc.arg(before)::timestamptz
   AND NOT EXISTS (SELECT 1 FROM device_end_users u WHERE u.app_id = x.app_id AND u.environment_id = x.environment_id);

-- name: ListApprovalPushTokens :many
-- The push tokens of the devices to notify, with the language of each.
SELECT sqlc.embed(t), d.locale
  FROM device_push_tokens t
  JOIN devices d ON d.id = t.device_id
 WHERE t.environment_id = sqlc.arg(environment_id) AND t.device_id = ANY (sqlc.arg(devices)::uuid[]) AND d.revoked_at IS NULL
 ORDER BY t.device_id;
