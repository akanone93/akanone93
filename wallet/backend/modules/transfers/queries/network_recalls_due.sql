-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.id::text, r.movement_id, r.reason_code FROM transfer.recall r
WHERE r.receiver_party_id IS NULL AND r.state = 'asked' AND r.id >= $1::text::uuid
    AND NOT EXISTS (SELECT 1 FROM transfer.recall_sent s WHERE s.recall_id = r.id)
ORDER BY r.id
LIMIT $2
