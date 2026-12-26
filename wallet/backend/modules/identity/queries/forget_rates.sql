-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- In portions, past what another instance holds.
DELETE FROM identity.token_rate AS a WHERE a.ctid = ANY (ARRAY(
    SELECT s.ctid FROM identity.token_rate AS s
    WHERE s.minute <= transaction_timestamp() - interval '1 day'
    ORDER BY s.minute LIMIT 1000 FOR UPDATE SKIP LOCKED))
RETURNING a.minute
