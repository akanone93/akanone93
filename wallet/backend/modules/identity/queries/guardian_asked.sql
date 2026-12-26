-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The latest question to this guardian for this child and phone key.
SELECT a.id, a.content, transaction_timestamp() >= a.expires_at,
    (SELECT s.state FROM identity.approval_state AS s WHERE s.approval_id = a.id
        ORDER BY s.no DESC LIMIT 1)
FROM identity.guardian_question AS q
JOIN identity.approval AS a ON a.id = q.approval_id
WHERE q.child_id = $1 AND a.party_id = $2 AND q.phone_key = $3
ORDER BY a.created_at DESC, a.id DESC
LIMIT 1
