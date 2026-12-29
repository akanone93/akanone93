-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO lending.application (id, borrower, party_id, acting_for, product_code,
    product_version, currency, channel, language, lifetime_days, state, expires_at)
SELECT j->>'id', j->>'borrower', j->>'party_id', j->>'acting_for', j->>'product_code',
    (j->>'product_version')::integer, j->>'currency', j->>'channel', j->>'language',
    (j->>'lifetime_days')::integer, 'started', transaction_timestamp()
FROM (SELECT $1::text::jsonb AS j) AS s
