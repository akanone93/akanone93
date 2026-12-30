-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- In portions, past what another instance holds.
DELETE FROM identity.attempt_pair AS a WHERE a.ctid = ANY (ARRAY(
    SELECT s.ctid FROM identity.attempt_pair AS s
    WHERE s.window_at <= transaction_timestamp() - interval '1 hour'
    ORDER BY s.window_at LIMIT 1000 FOR UPDATE SKIP LOCKED))
RETURNING a.window_at
