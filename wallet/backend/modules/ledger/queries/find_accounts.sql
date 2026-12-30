-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id, a.code, a.class, a.normal_side, a.currency, a.owner_ref, a.policy, a.overdraft_limit,
    a.busy, a.status, (extract(epoch FROM a.opened_at) * 1000)::bigint,
    (extract(epoch FROM a.closed_at) * 1000)::bigint
FROM unnest($1::uuid[]) WITH ORDINALITY AS w (id, place)
JOIN ledger.account AS a ON a.id = w.id ORDER BY w.place LIMIT 100
