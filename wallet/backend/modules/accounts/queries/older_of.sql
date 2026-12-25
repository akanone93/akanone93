-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.ready FROM accounts.older AS o WHERE o.link = $1 LIMIT 1000
