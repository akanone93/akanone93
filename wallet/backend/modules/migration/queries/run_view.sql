-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object(
    'use', r.use_kind, 'environment', r.environment, 'state', r.state, 'paused', r.paused,
    'files', coalesce((SELECT jsonb_agg(jsonb_build_object('objectType', f.object_type,
            'templateVersion', f.version, 'sha256', encode(f.sha256, 'hex')) ORDER BY f.object_type)
        FROM migration.file AS f WHERE f.run_id = r.id), '[]'),
    'differences', coalesce((SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
            'difference', coalesce(t.name, a.name), 'trial', coalesce(t.value, 0)::text,
            'real', coalesce(a.value, 0)::text, 'cause', e.cause)) ORDER BY coalesce(t.name, a.name))
        FROM (SELECT g.name, g.value FROM migration.figure AS g WHERE g.run_id = r.id AND g.phase = 'trial') AS t
        FULL JOIN (SELECT g.name, g.value FROM migration.figure AS g WHERE g.run_id = r.id AND g.phase = 'real') AS a
            ON a.name = t.name
        LEFT JOIN migration.explanation AS e ON e.run_id = r.id AND e.difference = coalesce(t.name, a.name)
        WHERE r.state IN ('compared', 'accepted', 'finished', 'failed')
            AND coalesce(t.value, 0) <> coalesce(a.value, 0)), '[]')
    )::text, r.trial_of
FROM migration.run AS r WHERE r.id = $1
