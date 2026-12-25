-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT a.id, a.kind, a.subject, a.party_id, a.level, a.content, a.content_hash, a.session_id,
    a.expires_at, transaction_timestamp() >= a.expires_at,
    (SELECT s.state FROM identity.approval_state AS s WHERE s.approval_id = a.id
        ORDER BY s.no DESC LIMIT 1)
FROM identity.approval AS a
WHERE a.reference = $1
