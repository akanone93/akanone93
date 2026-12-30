-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, mid, source, state, pricing.ms(read_at), pricing.ms(ends_at),
    requested_by, confirmed_by
FROM pricing.rates WHERE base = $1 AND quote = $2
ORDER BY read_at DESC, id DESC
LIMIT 100
