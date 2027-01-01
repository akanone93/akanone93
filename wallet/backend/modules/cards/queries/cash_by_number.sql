-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- An order whose code may still be typed.
SELECT o.id::text FROM cards.cash_order AS o
WHERE o.number = $1 AND o.state IN ('ready', 'asked') LIMIT 1
