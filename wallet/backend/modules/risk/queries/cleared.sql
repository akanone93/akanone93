-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.place
FROM unnest($2::text[], $3::text[], $4::text[]) WITH ORDINALITY AS a (list, entry, print, place)
WHERE EXISTS (SELECT 1 FROM risk.clearance AS c
    WHERE c.subject = $1 AND c.list = a.list AND c.entry = a.entry
        AND c.entry_fingerprint = a.print AND c.person_fingerprint = $5
        AND c.valid_until > transaction_timestamp())
LIMIT 1000
