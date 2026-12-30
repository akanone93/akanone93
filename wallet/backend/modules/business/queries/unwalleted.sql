-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT cardinality(a.wallet_ids) = 0 FROM business.account a WHERE a.id = $1
LIMIT 1
