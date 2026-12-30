-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (SELECT count(*) FROM ledger.account) + (SELECT count(*) FROM ledger.journal)
    + (SELECT count(*) FROM ledger.hold_change) + (SELECT count(*) FROM ledger.request)
    + (SELECT count(*) FROM ledger.account_change) + (SELECT count(*) FROM ledger.proof)
