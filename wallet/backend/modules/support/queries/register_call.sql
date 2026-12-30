-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.call (id, party_id, direction, topic, staff_id, open_until)
VALUES ($1, $2, 'out', $3, $4, date_trunc('milliseconds', transaction_timestamp())
    + make_interval(secs => $5::bigint))
RETURNING open_until
