-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.base, r.quote, r.mid, r.state, pricing.ms(r.read_at), pricing.ms(r.ends_at),
    p.suspended_at IS NOT NULL
FROM pricing.rates AS r
JOIN pricing.rate_pairs AS p ON p.base = r.base AND p.quote = r.quote
WHERE r.base IN ($1, $2) AND r.quote IN ($1, $2) AND r.read_at <= pricing.at($3)
ORDER BY r.read_at DESC, r.id DESC
LIMIT 1
