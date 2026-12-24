-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.title, r.reason, r.state, r.etag, r.snapshot_number,
    ARRAY(SELECT m.id::text FROM config.member m WHERE m.release_id = r.id ORDER BY m.kind, m.name)
FROM config.release r WHERE r.id = $1
LIMIT 1
