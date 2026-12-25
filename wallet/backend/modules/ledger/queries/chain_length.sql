-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT greatest(coalesce((SELECT max(b.block_no) FROM ledger.block AS b), 0),
    coalesce((SELECT max(j.block_no) FROM ledger.block_journal AS j), 0)) LIMIT 1
