-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, m.state, d.deadline_ms, s.connector, s.request_key, s.sent_ms, s.not_after_ms,
    e.next_ms, e.enquiries, v.done, v.network_ref, v.source, d.send_until_ms
FROM movement.movement AS m
JOIN movement.deadline AS d ON d.movement_id = m.id
LEFT JOIN movement.sent AS s ON s.movement_id = m.id
LEFT JOIN movement.enquiry AS e ON e.movement_id = m.id
LEFT JOIN movement.verdict AS v ON v.movement_id = m.id
WHERE m.id = ANY ($1)
LIMIT cardinality($1)
