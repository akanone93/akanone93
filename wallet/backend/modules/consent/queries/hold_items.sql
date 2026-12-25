-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE consent.run_item AS i SET outcome = 'held'
WHERE i.run_id = $1::text::uuid AND i.category = $2 AND i.module = $3 AND i.item_id = ANY ($4)
    AND consent.covered(i.subjects, i.category)
RETURNING i.item_id
