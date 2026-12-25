-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT json_build_object('id', s.id::text, 'obligation_code', 'suspicious_activity',
    'due_at', (extract(epoch FROM s.due_at) * 1000)::bigint, 'state', s.state,
    'report_id', s.id::text, 'sha256', encode(s.sha256, 'hex'), 'preparer', s.preparer,
    'approver', s.approver, 'attempt', 1,
    'channel', CASE WHEN s.send_ref IS NOT NULL THEN 'connector' END,
    'receipt_ref', s.receipt_ref, 'send_ref', s.send_ref, 'alerted', s.alerted,
    'sending_since', (extract(epoch FROM s.sending_since) * 1000)::bigint,
    'parties', s.parties)::text
FROM report.sar s
WHERE s.state IN ('approved', 'sending') AND s.send_ref IS NOT NULL
    AND ($1::uuid IS NULL OR s.id > $1)
ORDER BY s.id
LIMIT 100
