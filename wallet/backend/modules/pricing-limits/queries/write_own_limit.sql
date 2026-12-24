-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE pricing.own_limits SET amount = $4, waiting_amount = $5,
    waiting_from = pricing.at($6), changed_at = pricing.at($7)
WHERE party = $1 AND group_code = $2 AND period = $3
