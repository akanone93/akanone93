-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE pricing.own_hours SET waiting_from_minute = NULL, waiting_from = NULL,
    changed_at = pricing.at($2)
WHERE party = $1 AND waiting_from > pricing.at($2)
