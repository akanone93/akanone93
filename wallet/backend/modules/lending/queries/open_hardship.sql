-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT true FROM lending.hardship AS h
WHERE h.loan_id = $1 AND h.state IN ('requested', 'proposed') LIMIT 1
