-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.number FROM ledger.proof AS p WHERE p.finished_at IS NOT NULL ORDER BY p.number DESC LIMIT 1
