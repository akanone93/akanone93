-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.state, p.reported, p.loan_id FROM lending.provider_repayment AS p WHERE p.movement_id = $1 LIMIT 1
