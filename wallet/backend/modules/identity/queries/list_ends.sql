-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What has ended from the position on and may still have a token. A person whose access is
-- open again is named by persons_back.
SELECT e.kind, CASE WHEN e.kind <> 'key' THEN e.subject::uuid END,
    CASE WHEN e.kind = 'key' THEN e.subject END, e.xid::text
FROM identity.ended AS e
WHERE e.xid >= $1::text::xid8 AND e.at > transaction_timestamp() - interval '10 minutes'
    AND NOT (e.kind = 'person' AND EXISTS (SELECT 1 FROM identity.access AS a
        WHERE a.party_id::text = e.subject AND a.state = 'open'))
ORDER BY e.xid, e.no LIMIT 10000
