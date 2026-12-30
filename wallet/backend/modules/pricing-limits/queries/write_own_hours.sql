-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE pricing.own_hours SET from_minute = $3::bigint, waiting_from_minute = $4::bigint,
    waiting_from = pricing.at($5), changed_at = pricing.at($6)
WHERE party = $1 AND limit_code = $2
