-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Counts and durations only: no column that names or describes a person is read.
WITH app AS (
    SELECT a.id, a.journey_code AS journey, a.channel, a.state, a.reason, a.created_at
    FROM onboarding.application AS a
    WHERE a.created_at >= $1::text::date AND a.created_at < $2::text::date + 1
        AND a.journey_code = coalesce($3, a.journey_code) AND a.channel = coalesce($4, a.channel)
), timed AS (
    SELECT p.journey, p.channel, s.code, extract(epoch FROM s.done_at - coalesce(lag(s.done_at)
        OVER (PARTITION BY s.application_id ORDER BY s.done_at, s.code), p.created_at)) AS seconds
    FROM app AS p JOIN onboarding.step AS s ON s.application_id = p.id
    -- A step taken over from an earlier application was not done in this one.
    WHERE s.status = 'done' AND s.done_at >= p.created_at
), steps AS (
    SELECT t.journey, t.channel, t.code, count(*) AS n,
        percentile_disc(0.5) WITHIN GROUP (ORDER BY t.seconds) AS median
    FROM timed AS t GROUP BY t.journey, t.channel, t.code
), reasons AS (
    SELECT p.journey, p.channel, p.reason, count(*) AS n FROM app AS p
    WHERE p.state = 'refused' AND p.reason IS NOT NULL GROUP BY p.journey, p.channel, p.reason
)
SELECT json_build_object('journeyCode', p.journey, 'channel', p.channel,
    'started', count(*),
    'completed', count(*) FILTER (WHERE p.state = 'completed'),
    'refused', count(*) FILTER (WHERE p.state = 'refused'),
    'abandoned', count(*) FILTER (WHERE p.state = 'abandoned'),
    'expired', count(*) FILTER (WHERE p.state = 'expired'),
    'steps', (SELECT coalesce(json_agg(json_build_object('code', s.code, 'count', s.n,
            'seconds', floor(s.median)) ORDER BY s.code), '[]')
        FROM (SELECT s.code, s.n, s.median FROM steps AS s WHERE s.journey = p.journey AND s.channel = p.channel
            ORDER BY s.code LIMIT 100) AS s),
    'reasons', (SELECT coalesce(json_agg(json_build_object('code', r.reason, 'count', r.n)
            ORDER BY r.reason), '[]')
        FROM (SELECT r.reason, r.n FROM reasons AS r WHERE r.journey = p.journey AND r.channel = p.channel
            ORDER BY r.reason LIMIT 100) AS r))::text
FROM app AS p
GROUP BY p.journey, p.channel
ORDER BY p.journey, p.channel
LIMIT 1000
