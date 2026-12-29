-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT stop_state, stop_no, stop_by, stop_channel, stop_reason, stop_device, stop_session,
    stop_at, undo_until, coalesce(undo_until >= transaction_timestamp(), false), order_id,
    stop_order, lift_no, lift_at, lift_device
FROM trust.protection WHERE party_id = $1
LIMIT 1
