-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT json_build_object('id', r.id::text, 'state', r.state, 'spec', r.spec,
    'requested_by', r.requested_by, 'changed_lines', 0, 'superseded', false,
    'attempts', r.attempts,
    'receivers', coalesce((SELECT json_agg(s.receiver) FROM report.sent s WHERE s.run_id = r.id),
        '[]'::json))::text
FROM report.run r
WHERE r.state = 'ready' AND starts_with(r.requested_by, 'sch_')
    AND NOT EXISTS (SELECT 1 FROM report.notified n WHERE n.run_id = r.id)
    AND ($1::uuid IS NULL OR r.id = $1)
ORDER BY r.requested_at, r.id
LIMIT 100
