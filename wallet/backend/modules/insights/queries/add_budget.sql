-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.budget (party_id, consent_no, category, currency, amount, period,
    start_day, from_date, to_date, carry_over, state, created_on)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8::text::date, $9::text::date, $10, $11,
    $12::text::date)
RETURNING id::text
