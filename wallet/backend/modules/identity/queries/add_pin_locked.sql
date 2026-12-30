-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Once for each lock: the next one needs a new PIN between them.
INSERT INTO identity.signal (kind, party_id, session_id, device_id)
SELECT 'pin_locked', $1, $2, $3 WHERE NOT EXISTS (
    SELECT FROM identity.signal AS l WHERE l.party_id = $1 AND l.kind = 'pin_locked' AND NOT EXISTS (
        SELECT FROM identity.signal AS n WHERE n.party_id = $1 AND n.id > l.id
            AND n.kind IN ('pin_changed', 'recovery_completed')))
