-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT a.id, CASE WHEN a.subject = 'guardian' THEN 'guardian' ELSE a.kind END, a.content, a.level, s.state, q.channel, q.asked_at, a.expires_at,
    transaction_timestamp() >= a.expires_at, q.browser, q.place
FROM identity.approval AS a
JOIN identity.question AS q ON q.approval_id = a.id
JOIN LATERAL (SELECT t.state, t.at FROM identity.approval_state AS t WHERE t.approval_id = a.id
    ORDER BY t.no DESC LIMIT 1) AS s ON true
WHERE a.party_id = $1 AND (a.created_at > transaction_timestamp() - interval '15 minutes'
        OR (a.subject = 'guardian' AND a.created_at > transaction_timestamp() - interval '72 hours'))
    AND a.session_id IS DISTINCT FROM $2 AND (q.asked_device IS NULL OR q.asked_device = $3)
    AND a.content IS NOT NULL
    AND (s.state IN ('open', 'partial') OR s.at > transaction_timestamp() - interval '10 minutes')
ORDER BY a.created_at DESC LIMIT $4
