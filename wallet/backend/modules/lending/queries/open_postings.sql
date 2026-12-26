-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.loan_id, p.origin, p.number, p.account, p.amount FROM lending.posting AS p
WHERE p.state = 'open' ORDER BY p.loan_id, p.origin, p.number LIMIT $1
