-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id, d.type, d.number, d.country, d.issued_on, d.expires_on, d.source,
    d.verification_id, d.image_refs, d.state
FROM party.document AS d WHERE d.party_id = $1 AND d.state <> 'replaced'
ORDER BY d.type, d.id
LIMIT 50
