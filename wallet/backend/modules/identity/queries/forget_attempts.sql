-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- In portions, past what another instance holds.
DELETE FROM identity.attempt AS a WHERE a.ctid = ANY (ARRAY(
    SELECT s.ctid FROM identity.attempt AS s
    WHERE s.kind IN ('address', 'phone_numbers', 'number_phones')
        AND s.window_at <= transaction_timestamp() - interval '1 hour'
    ORDER BY s.window_at LIMIT 1000 FOR UPDATE SKIP LOCKED))
RETURNING a.kind
