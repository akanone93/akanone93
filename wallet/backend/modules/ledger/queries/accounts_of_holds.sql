-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT h.account_id FROM ledger.hold AS h WHERE h.id = ANY ($1) LIMIT 1000
