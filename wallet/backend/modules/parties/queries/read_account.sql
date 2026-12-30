-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.module, a.owner_id, a.kind, a.name, a.address, a.country, a.institution,
    a.number, p.contact_key
FROM party.external_account AS a
JOIN party.party AS p ON p.id = a.owner_id AND p.state <> 'erased'
WHERE a.id = $1
LIMIT 1
