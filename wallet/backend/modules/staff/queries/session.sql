-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.id, s.person_id, s.credential_id, p.place, s.network, s.started_at, s.last_seen_at, s.ends_at,
    s.ended_at IS NULL, s.browser_key
FROM staff.session AS s JOIN staff.person AS p ON p.id = s.person_id WHERE s.id = $1
LIMIT 1
