-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE pricing.rate_pairs SET suspended_at = NULL, suspended_by = NULL
WHERE base = $1 AND quote = $2 AND suspended_at IS NOT NULL
