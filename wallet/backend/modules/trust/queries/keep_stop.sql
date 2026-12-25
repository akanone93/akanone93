-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.protection SET stop_state = 'active', lift_way = NULL, lift_at = NULL,
    lift_person = NULL, lift_device = NULL, lift_approval = NULL, lift_strength = NULL,
    lift_content = NULL, lift_session = NULL, lift_face = NULL, lift_staff = NULL,
    lift_second = NULL, lift_sent_at = NULL, lift_risk_ok = false, lift_watch_ok = false,
    lift_tries = 0, lift_next_at = NULL
WHERE party_id = $1 AND stop_state = 'lifting'
