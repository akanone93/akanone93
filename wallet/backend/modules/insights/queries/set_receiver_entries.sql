-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.entry SET category = $3, source = 'customer', etag = etag + 1
WHERE party_id = $1 AND receiver_key = $2 AND entry_id <> $4::text::uuid AND kind <> 'cash'
    AND ($3 NOT LIKE 'income.%' OR direction = 'in')
    AND (category <> $3 OR source <> 'customer')
RETURNING entry_id::text, category
