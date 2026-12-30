-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT a.state, a.cooling_off_until, a.security_event, a.security_event_at, a.sim_checked_at,
    a.sim_changed_at,
    EXISTS (SELECT FROM identity.device AS d
        JOIN identity.device_key AS k ON k.device_id = d.id AND k.kind = 'approval'
            AND k.ended_at IS NULL AND k.guard_state = 'entered'
        WHERE d.party_id = a.party_id AND d.state = 'trusted')
FROM identity.access AS a
WHERE a.party_id = $1
LIMIT 1
