-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id, a.code, a.class, a.normal_side, a.currency, a.owner_ref, a.policy, a.overdraft_limit,
    a.busy, a.status, (extract(epoch FROM a.opened_at) * 1000)::bigint,
    (extract(epoch FROM a.closed_at) * 1000)::bigint
FROM ledger.account AS a
WHERE a.owner_ref = $8::text AND ($1::text IS NULL OR a.code = $1)
    AND ($2::text IS NULL OR a.class = $2)
    AND ($3::text IS NULL OR a.currency = $3) AND ($4::text IS NULL OR a.status = $4)
    AND (a.opened_at, a.id) < (timestamptz 'epoch' + $5::bigint * interval '1 millisecond', $6)
ORDER BY a.opened_at DESC, a.id DESC LIMIT $7
