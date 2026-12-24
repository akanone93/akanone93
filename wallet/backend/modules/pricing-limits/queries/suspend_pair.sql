-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE pricing.rate_pairs SET suspended_at = pricing.at($3), suspended_by = $4
WHERE base = $1 AND quote = $2 AND suspended_at IS NULL
