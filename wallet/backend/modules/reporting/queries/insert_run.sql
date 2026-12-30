-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.run (id, definition_code, definition_version, period_from, period_to,
    request_digest, state, spec, family, requested_by, requested_at)
SELECT $1, s.j->>'definition_code', (s.j->>'version')::integer, (s.j->>'period_from')::date,
    (s.j->>'period_to')::date, $3, 'queued', $2, $4, $5,
    timestamptz 'epoch' + $6::bigint * interval '1 millisecond'
FROM (SELECT $2::text::jsonb AS j) AS s
ON CONFLICT (request_digest) WHERE state IN ('queued', 'running', 'ready') DO NOTHING
