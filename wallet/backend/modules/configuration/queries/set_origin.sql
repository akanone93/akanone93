-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.release SET intent = $2, intent_hash = $3, source_environment = $4,
    package_hash = decode($5, 'hex'), going_back = $6
WHERE id = $1 AND state = 'draft' AND intent IS NULL
RETURNING etag
