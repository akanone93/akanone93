-- name: GetPinnedFunction :one
-- The pin of a function version by an active release: a release that a
-- channel of the environment currently points at, and that pins the
-- version. A release carries the environment it was created in, so the
-- channel, not the pin, selects the environment: a promoted release pins
-- the same versions there (FN-006, ADR-0063).
SELECT rf.module_sha256, rf.placement
  FROM release_functions rf
  JOIN releases r ON r.id = rf.release_id
  JOIN channels c ON c.environment_id = $2 AND c.release_sequence = r.sequence
 WHERE rf.app_id = $1 AND rf.name = $3 AND rf.version = $4
 LIMIT 1;

-- name: GetEnvironmentVariablesByKey :many
SELECT key, value FROM environment_variables WHERE environment_id = $1 AND key = ANY(sqlc.arg(keys)::text[]);

-- name: GetDevSessionPinnedFunction :one
-- A version a device that has paired with a dev session of the app and
-- environment may invoke although no release pins it: one deployed in that
-- environment, as the dev bundles the device keeps (ADR-0118) are compiled
-- against the deployed versions. The session need not be live, so a kept app
-- calls its functions with Studio closed; never in a production environment
-- (DEV-003, ADR-0087 Revision).
SELECT fv.module_sha256, fv.placement
  FROM function_versions fv
  JOIN environments e ON e.id = fv.environment_id AND NOT e.production
 WHERE fv.app_id = $1 AND fv.environment_id = $2 AND fv.name = $3 AND fv.version = $4
   AND EXISTS (
       SELECT 1
         FROM dev_session_devices d
         JOIN dev_sessions s ON s.id = d.session_id
        WHERE d.device_id = sqlc.arg(device_id)::text
          AND s.app_id = fv.app_id AND s.environment_id = fv.environment_id);
