-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE savings.goal
SET exit_requested_at = transaction_timestamp(),
    exit_allowed_at = transaction_timestamp() + make_interval(hours => $2::bigint::integer)
WHERE id = $1 AND exit_requested_at IS NULL AND state <> 'closed'
    AND (lock_until IS NOT NULL OR lock_on_target)
