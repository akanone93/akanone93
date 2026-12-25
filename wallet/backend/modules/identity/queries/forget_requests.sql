-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- In portions, past what another instance holds.
DELETE FROM identity.request AS r WHERE r.ctid = ANY (ARRAY(
    SELECT s.ctid FROM identity.request AS s
    WHERE s.first_at <= transaction_timestamp() - interval '7 days'
    ORDER BY s.first_at LIMIT 1000 FOR UPDATE SKIP LOCKED))
RETURNING r.key
