-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT l.journal_id, l.account_id FROM ledger.line AS l WHERE l.journal_id = ANY ($1) LIMIT 1000000
