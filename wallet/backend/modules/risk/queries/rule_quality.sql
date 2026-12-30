-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH judged AS (
    SELECT d.subject, d.kind, d.rules, d.decision, d.amount, d.at,
        coalesce(bool_or(c.result = 'confirmed'), false) AS confirmed,
        coalesce(bool_or(c.state <> 'decided'), false) AS open,
        coalesce(bool_or(c.result IN ('false_alarm', 'false_report', 'not_confirmed')), false) AS cleared
    FROM risk.decision AS d
    LEFT JOIN LATERAL (
        SELECT k.state, k.result FROM risk.case_file AS k WHERE k.subject = d.subject
        UNION ALL
        SELECT k.state, k.result FROM risk.evidence AS e
        JOIN risk.case_file AS k ON k.id = e.case_id
        WHERE e.reference = d.subject
    ) AS c ON true
    WHERE d.at > transaction_timestamp() - interval '365 days' AND (d.rules && $1::text[]
        OR d.subject IN (SELECT subject FROM risk.case_file WHERE result = 'confirmed'
            UNION ALL SELECT e.reference FROM risk.evidence AS e
            JOIN risk.case_file AS k ON k.id = e.case_id WHERE k.result = 'confirmed'))
    GROUP BY d.id
), wanted AS (
    SELECT w.rule, ARRAY(SELECT DISTINCT j.kind FROM judged AS j WHERE w.rule = ANY (j.rules)) AS kinds
    FROM unnest($1::text[]) AS w (rule)
)
SELECT w.rule,
    count(DISTINCT j.subject) FILTER (WHERE w.rule = ANY (j.rules)),
    count(DISTINCT j.subject) FILTER (WHERE w.rule = ANY (j.rules) AND j.confirmed),
    count(DISTINCT j.subject) FILTER (WHERE w.rule = ANY (j.rules) AND NOT j.confirmed
        AND NOT j.open AND j.cleared),
    count(DISTINCT j.subject) FILTER (WHERE w.rule = ANY (j.rules) AND NOT j.confirmed AND j.open),
    count(DISTINCT j.subject) FILTER (WHERE NOT w.rule = ANY (j.rules) AND j.confirmed
        AND j.kind = ANY (w.kinds)
        AND NOT EXISTS (SELECT 1 FROM judged AS o WHERE o.subject = j.subject AND w.rule = ANY (o.rules))),
    coalesce((SELECT sum(s.amount) FROM (
        SELECT DISTINCT ON (x.subject) x.amount FROM judged AS x
        WHERE w.rule = ANY (x.rules) AND x.confirmed AND x.decision IN ('hold', 'refuse')
        ORDER BY x.subject, x.at) AS s), 0)::bigint,
    coalesce(bool_or(w.rule = ANY (j.rules) AND j.confirmed
        AND j.at > transaction_timestamp() - make_interval(secs => ($2::int4)::double precision)), false)
FROM wanted AS w
LEFT JOIN judged AS j ON true
GROUP BY w.rule
ORDER BY w.rule
LIMIT 101
