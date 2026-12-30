-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.release SET state = 'checked', etag = etag + 1
WHERE id = $1 AND state = 'draft'
RETURNING etag
