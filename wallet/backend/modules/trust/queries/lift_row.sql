-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT lift_way, lift_person, lift_device, lift_approval, lift_strength, lift_content,
    lift_session, lift_face, lift_staff, lift_second, lift_risk_ok, lift_watch_ok,
    coalesce(lift_at <= transaction_timestamp(), false)
FROM trust.protection WHERE party_id = $1 AND stop_state = $2
LIMIT 1
