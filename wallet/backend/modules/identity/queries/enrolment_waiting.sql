-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT r.device_id, k.enrolment FROM identity.recovery AS r
JOIN identity.device_key AS k ON k.device_id = r.device_id AND k.ended_at IS NULL
    AND k.guard_state = 'waiting'
WHERE r.id = $1 AND r.state = 'completed'
LIMIT 1
