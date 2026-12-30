-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT json_build_object('id', s.id::text, 'obligation_code', s.obligation_code,
    'definition_code', s.definition_code, 'due_at', (extract(epoch FROM s.due_at) * 1000)::bigint,
    'state', s.state, 'report_id', s.report_id::text, 'sha256', encode(s.sha256, 'hex'),
    'preparer', s.preparer, 'approver', s.approver, 'attempt', s.attempt, 'channel', s.channel,
    'receipt_ref', s.receipt_ref, 'send_ref', s.send_ref, 'alerted', s.alerted,
    'sending_since', (extract(epoch FROM s.sending_since) * 1000)::bigint)::text
FROM report.submission s
WHERE s.send_ref IS NOT NULL AND s.state <> 'submitted' AND ($1::uuid IS NULL OR s.id > $1)
ORDER BY s.id
LIMIT 100
