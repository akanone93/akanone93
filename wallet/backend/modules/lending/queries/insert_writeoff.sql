-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.writeoff (loan_id, amount, reason, staff, second_staff) VALUES ($1, $2, $3, $4, $5)
