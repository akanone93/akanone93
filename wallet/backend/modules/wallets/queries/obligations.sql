-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.kind, o.item FROM wallet.obligations($1) AS o
LIMIT 1000
