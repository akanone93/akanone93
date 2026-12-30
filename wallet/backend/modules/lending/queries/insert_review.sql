-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.application (id, borrower, party_id, acting_for, product_code,
    product_version, currency, channel, language, state, lifetime_days, expires_at, review_of)
SELECT $2, a.borrower, a.party_id, a.acting_for, a.product_code, a.product_version, a.currency,
    a.channel, a.language, 'started', a.lifetime_days, transaction_timestamp(), a.id
FROM lending.application AS a WHERE a.id = $1
