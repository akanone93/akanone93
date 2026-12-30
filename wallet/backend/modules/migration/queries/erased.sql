-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.export SET state = 'deleted', erased = $2
WHERE id = $1 AND state = 'confirmed'
