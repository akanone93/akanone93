-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.provider_repayment (movement_id, loan_id, amount) VALUES ($1, $2, $3)
ON CONFLICT (movement_id) DO NOTHING
