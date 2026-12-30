-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT base, quote FROM pricing.rates WHERE id = $1
LIMIT 1
