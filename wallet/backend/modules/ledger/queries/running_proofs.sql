-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.number FROM ledger.proof AS p WHERE p.result = 'running' ORDER BY p.number LIMIT 20
