-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.release SET state = 'withdrawn', etag = etag + 1
WHERE id = $1 AND etag = $2 AND state IN ('draft', 'checked', 'approved', 'scheduled')
RETURNING etag
