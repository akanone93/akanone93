-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT true FROM lending.penalty AS p WHERE p.loan_id = $1 AND p.charity LIMIT 1
