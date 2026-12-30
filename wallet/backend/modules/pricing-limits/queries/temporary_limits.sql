-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Of several grants of a limit that run, the newest one holds.
SELECT DISTINCT ON (limit_code) limit_code, maximum, currency
FROM pricing.temporary_limits
WHERE party = $1 AND from_at <= pricing.at($2) AND until_at > pricing.at($2)
ORDER BY limit_code, from_at DESC, id DESC
LIMIT 1000
