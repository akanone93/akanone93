-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT NOT EXISTS (SELECT 1 FROM transfer.sender_block b
        WHERE b.party_id = $1 AND b.blocked_party_id = $2)
    AND CASE coalesce((SELECT f.findable_by FROM transfer.preference f WHERE f.party_id = $1), $3)
        WHEN 'everyone' THEN true
        WHEN 'known' THEN EXISTS (SELECT 1 FROM transfer.payee p WHERE p.target_party_id = $1
                AND p.owner_party_id = $2 AND p.payment_count > 0)
            OR EXISTS (SELECT 1 FROM transfer.payee p WHERE p.target_party_id = $2
                AND p.owner_party_id = $1 AND p.payment_count > 0)
        ELSE false END
LIMIT 1
