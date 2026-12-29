-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT d.id, d.state = 'trusted' AND k.guard_state = 'entered',
    EXISTS (SELECT FROM identity.device AS o WHERE o.platform_device_id = d.platform_device_id
        AND o.party_id <> d.party_id AND o.state <> 'removed'),
    d.state = 'limited'
FROM identity.device_key AS k JOIN identity.device AS d ON d.id = k.device_id
WHERE k.thumbprint = $1 AND k.ended_at IS NULL AND k.party_id = $2
LIMIT 1
