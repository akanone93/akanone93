-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.entry SET category = $3, source = 'customer', etag = etag + 1
WHERE party_id = $1 AND entry_id = $2::text::uuid
RETURNING entry_id::text, category
