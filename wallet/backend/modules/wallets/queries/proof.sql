-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.business_date::text, p.version, p.kind, p.result, p.on_its_way_in, p.on_its_way_out,
    p.cover, p.interest_owed, p.required, p.own_money, p.accounts, p.items, p.missing, p.tolerance,
    (extract(epoch FROM p.made_at) * 1000)::bigint
FROM wallet.proof AS p
WHERE p.currency = $1 AND ($2::text IS NULL OR p.business_date = $2::text::date)
    AND ($3::integer IS NULL OR p.version = $3::integer)
ORDER BY p.business_date DESC, p.version DESC LIMIT 1
