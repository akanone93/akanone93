-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.protection SET stop_state = 'none', stop_by = NULL, stop_channel = NULL,
    stop_reason = NULL, stop_device = NULL, stop_session = NULL, stop_at = NULL,
    undo_until = NULL, order_id = NULL, stop_order = NULL, lift_way = NULL, lift_at = NULL,
    lift_person = NULL, lift_device = NULL, lift_approval = NULL, lift_strength = NULL,
    lift_content = NULL, lift_session = NULL, lift_face = NULL, lift_staff = NULL,
    lift_second = NULL, lift_sent_at = NULL, lift_next_at = NULL, unsettled_until = NULL,
    lift_risk_ok = true, lift_watch_ok = true
WHERE party_id = $1 AND lift_no = $2 AND stop_state = 'lifting'
    AND lift_risk_ok AND lift_watch_ok
