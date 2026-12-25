-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.debit (loan_id, business_date, slot, amount, floor, state)
VALUES ($1, $2::text::date, $3, $4, $5, 'sent') ON CONFLICT DO NOTHING
