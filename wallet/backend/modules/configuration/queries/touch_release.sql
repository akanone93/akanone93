-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.release SET state = 'draft', etag = etag + 1
WHERE id = $1 AND state IN ('draft', 'checked') AND ($2::bigint IS NULL OR etag = $2)
RETURNING etag
