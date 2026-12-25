-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT base, quote, mid FROM pricing.reference_rates WHERE day = $1::text::date
ORDER BY base, quote
LIMIT 1000
