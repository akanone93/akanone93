-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.protection SET stop_state = 'lifting', lift_no = lift_no + 1, lift_way = $3,
    lift_at = transaction_timestamp() + $4::bigint * interval '1 second', lift_person = $5,
    lift_device = $6, lift_approval = $7, lift_strength = $8, lift_content = $9,
    lift_session = $10, lift_face = $11, lift_staff = $12, lift_second = $13,
    lift_next_at = transaction_timestamp() + $4::bigint * interval '1 second'
WHERE party_id = $1 AND stop_no = $2 AND stop_state = 'active'
RETURNING lift_at
