-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM cards.debt AS d WHERE d.holder = $1 AND d.state = 'open' LIMIT 1
