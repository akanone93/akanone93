-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT min(r.block_no) FROM ledger.root AS r
WHERE NOT EXISTS (SELECT FROM ledger.block AS b
    WHERE b.block_no = r.block_no AND b.root = r.head) LIMIT 1
