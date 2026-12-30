-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.imported AS i SET removed = true FROM migration.run AS r
WHERE r.id = $1 AND i.environment = r.environment AND i.run_id = r.id AND NOT i.removed
    AND i.object_type IN ('opening_balance', 'history', 'code_translation')
