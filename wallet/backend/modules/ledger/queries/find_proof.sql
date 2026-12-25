-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.kind, to_char(p.from_date, 'YYYY-MM-DD'), to_char(p.to_date, 'YYYY-MM-DD'), p.result,
    (extract(epoch FROM p.started_at) * 1000)::bigint,
    (extract(epoch FROM p.finished_at) * 1000)::bigint
FROM ledger.proof AS p WHERE p.number = $1 LIMIT 1
