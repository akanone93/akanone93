-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT jsonb_strip_nulls(jsonb_build_object(
    'use', r.use_kind, 'environment', r.environment, 'state', r.state, 'paused', r.paused,
    'files', coalesce((SELECT jsonb_agg(jsonb_build_object('objectType', f.object_type,
            'templateVersion', f.version, 'sha256', encode(f.sha256, 'hex')) ORDER BY f.object_type)
        FROM migration.file AS f WHERE f.run_id = r.id), '[]'),
    'counts', coalesce((SELECT jsonb_agg(c.one ORDER BY c.step) FROM (
            SELECT l.step, jsonb_build_object('objectType', l.object_type, 'read', count(*),
                'valid', count(*) FILTER (WHERE l.result IS DISTINCT FROM 'rejected'),
                'created', count(*) FILTER (WHERE l.result IN ('created', 'matched')),
                'skipped', count(*) FILTER (WHERE l.result = 'skipped'),
                'rejected', count(*) FILTER (WHERE l.result = 'rejected')) AS one
            FROM migration.line AS l WHERE l.run_id = r.id AND l.generation = r.generation
            GROUP BY l.step, l.object_type) AS c), '[]'),
    'controlSums', coalesce((SELECT jsonb_agg(jsonb_build_object('currency', t.currency,
            'balancesInFile', jsonb_build_object('currencyCode', t.currency, 'minorUnits', coalesce((
                SELECT g.value FROM migration.figure AS g WHERE g.run_id = r.id AND g.phase = 'trial'
                    AND g.name = 'sum_' || lower(t.currency)), 0)::text),
            'posted', jsonb_build_object('currencyCode', t.currency,
                'minorUnits', migration.posted(r.id, t.currency)::text),
            'safeguarded', jsonb_build_object('currencyCode', t.currency,
                'minorUnits', t.safeguarded::text)) ORDER BY t.currency)
        FROM migration.total AS t WHERE t.run_id = r.id AND t.safeguarded IS NOT NULL), '[]'),
    'differences', coalesce((SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
            'difference', coalesce(t.name, a.name), 'trial', coalesce(t.value, 0)::text,
            'real', coalesce(a.value, 0)::text, 'cause', e.cause)) ORDER BY coalesce(t.name, a.name))
        FROM (SELECT g.name, g.value FROM migration.figure AS g WHERE g.run_id = r.id AND g.phase = 'trial') AS t
        FULL JOIN (SELECT g.name, g.value FROM migration.figure AS g WHERE g.run_id = r.id AND g.phase = 'real') AS a
            ON a.name = t.name
        LEFT JOIN migration.explanation AS e ON e.run_id = r.id AND e.difference = coalesce(t.name, a.name)
        WHERE r.state IN ('compared', 'accepted', 'finished', 'failed')
            AND coalesce(t.value, 0) <> coalesce(a.value, 0)), '[]'),
    'totalsHash', CASE WHEN r.state IN ('compared', 'accepted', 'finished')
        THEN migration.totals_hash(r.id) END,
    'signatures', migration.signatures(r.id)
    ))::text, r.trial_of
FROM migration.run AS r WHERE r.id = $1
LIMIT 1
