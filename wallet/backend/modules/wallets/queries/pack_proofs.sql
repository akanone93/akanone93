-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The proofs of the last days, newest first.
SELECT p.business_date::text, p.version, p.kind, p.result, p.cover, p.required, p.own_money,
    p.largest_unexplained
FROM wallet.proof AS p
WHERE p.currency = $1 AND p.business_date BETWEEN $2::text::date - 30 AND $2::text::date
ORDER BY p.business_date DESC, p.version DESC LIMIT 200
