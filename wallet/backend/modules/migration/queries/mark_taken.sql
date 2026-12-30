-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.line SET taken = true
WHERE run_id = $1 AND generation = $2 AND step = $3 AND line <= $4 AND result IS NULL AND NOT taken
