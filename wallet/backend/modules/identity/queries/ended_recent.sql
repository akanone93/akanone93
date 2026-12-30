-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT kind, CASE WHEN kind <> 'key' THEN subject::uuid END,
    CASE WHEN kind = 'key' THEN subject END, at, xid::text
FROM identity.ended
WHERE at > transaction_timestamp() - interval '10 minutes'
ORDER BY xid, no LIMIT 1000
