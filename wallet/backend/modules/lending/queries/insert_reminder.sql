-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.reminder (loan_id, anchor, step) VALUES ($1, $2::text::date, $3)
ON CONFLICT DO NOTHING RETURNING true
