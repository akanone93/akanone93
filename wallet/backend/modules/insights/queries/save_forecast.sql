-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.forecast (party_id, account_id, made_on, consent_no, currency, made_at,
    incomplete, expected, low, high)
VALUES ($1, $2, $3::text::date, $4, $5, $6, $7, $8, $9, $10)
ON CONFLICT (party_id, account_id, made_on) DO UPDATE SET currency = excluded.currency,
    made_at = excluded.made_at, incomplete = excluded.incomplete, expected = excluded.expected,
    low = excluded.low, high = excluded.high
