-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO staff.session
    (id, person_id, credential_id, browser_key, network, started_at, last_seen_at, ends_at)
VALUES ($1, $2, $3, $4, $5, date_trunc('milliseconds', transaction_timestamp()),
    date_trunc('milliseconds', transaction_timestamp()),
    date_trunc('milliseconds', transaction_timestamp()) + $6::integer * interval '1 second')
RETURNING id
