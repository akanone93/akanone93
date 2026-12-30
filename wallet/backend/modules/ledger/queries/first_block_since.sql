-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT min(b.block_no) FROM ledger.block_journal AS b WHERE b.business_date >= $1::text::date LIMIT 1
