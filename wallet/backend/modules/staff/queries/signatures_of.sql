-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.change_id, s.person_id, k.credential_id, s.origin, s.nonce, s.authenticator_data,
    s.client_data, s.signature, s.signed_at
FROM staff.signature AS s JOIN staff.credential AS k ON k.id = s.credential_id
WHERE s.change_id = ANY ($1) AND NOT s.void
ORDER BY s.change_id, s.signed_at, s.person_id
LIMIT 500000
