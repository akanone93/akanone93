-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.protection SET stop_state = 'active', stop_no = stop_no + 1, stop_by = $2,
    stop_channel = $3, stop_reason = $4, stop_device = $5, stop_session = $6,
    stop_at = transaction_timestamp(),
    undo_until = transaction_timestamp() + $7::bigint * interval '1 second',
    order_id = NULL, stop_order = NULL
WHERE party_id = $1 AND stop_state = 'none'
RETURNING stop_no, stop_at
