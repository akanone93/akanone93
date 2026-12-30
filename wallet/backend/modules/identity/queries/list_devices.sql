-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT d.id, d.party_id, d.name, d.model, d.system, d.state, d.removed_reason, d.assurance,
    d.trust_basis, d.last_place, d.registered_at, d.trusted_at,
    (SELECT max(s.last_token_at) FROM identity.session AS s WHERE s.device_id = d.id),
    d.removed_at,
    EXISTS (SELECT FROM identity.device_key AS k WHERE k.device_id = d.id AND k.kind = 'approval'
        AND k.ended_at IS NULL AND k.guard_state = 'entered'),
    EXISTS (SELECT FROM identity.device_key AS k WHERE k.device_id = d.id AND k.kind = 'phone'
        AND k.ended_at IS NULL AND k.guard_state = 'entered')
FROM identity.device AS d
WHERE d.party_id = $1 AND d.state <> 'removed' AND ($2::uuid IS NULL OR d.id < $2)
ORDER BY d.id DESC
LIMIT $3
