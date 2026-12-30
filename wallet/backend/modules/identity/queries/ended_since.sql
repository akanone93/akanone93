-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT kind, CASE WHEN kind <> 'key' THEN subject::uuid END,
    CASE WHEN kind = 'key' THEN subject END, at, xid::text
FROM identity.ended
WHERE xid >= $1::text::xid8
ORDER BY xid, no LIMIT 1000
