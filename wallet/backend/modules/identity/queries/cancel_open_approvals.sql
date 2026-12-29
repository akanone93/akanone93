-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.approval_state (approval_id, state)
SELECT a.id, 'cancelled' FROM identity.approval AS a
WHERE a.party_id = $1 AND a.created_at > transaction_timestamp() - interval '1 day'
    AND (SELECT s.state FROM identity.approval_state AS s WHERE s.approval_id = a.id
        ORDER BY s.no DESC LIMIT 1) IN ('review', 'open', 'partial', 'granted')
