-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.n, r.journals, r.head, r.previous FROM ledger.root AS r
WHERE r.handed_at IS NULL ORDER BY r.n LIMIT 100
