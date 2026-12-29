-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.sealed, c.by_staff, c.ends_on::text, p.contact_key
FROM party.care AS c
JOIN party.party AS p ON p.id = c.party_id AND p.state IN ('prospect', 'active', 'restricted')
WHERE c.party_id = $1 AND c.ends_on >= $2::text::date
LIMIT 1
