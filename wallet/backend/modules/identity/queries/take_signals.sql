-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What this transaction has written down and not yet told.
WITH taken AS (
    UPDATE identity.signal SET told = true WHERE xid = pg_current_xact_id() AND NOT told
    RETURNING id, kind, party_id, session_id, device_id, key, first, code
)
SELECT t.kind, t.party_id, t.session_id, t.device_id, t.key, t.first, t.code, s.channel, s.way,
    s.path, s.end_reason, coalesce(d.removed_reason, 'blocked'), a.blocked_by, a.reason,
    a.cooling_off_until
FROM taken AS t
LEFT JOIN identity.session AS s ON s.id = t.session_id
LEFT JOIN identity.device AS d ON d.id = t.device_id
LEFT JOIN identity.access AS a ON a.party_id = t.party_id
ORDER BY t.id
LIMIT 1000
