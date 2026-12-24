-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT d.party_id, d.name, d.model, d.system, d.state, d.assurance, d.trust_basis, d.last_place,
    d.registered_at, d.trusted_at, d.last_used_at,
    EXISTS (SELECT FROM identity.device_key AS k WHERE k.device_id = d.id AND k.kind = 'approval'
        AND k.ended_at IS NULL AND k.guard_state = 'entered')
FROM identity.device AS d WHERE d.id = $1
LIMIT 1
