-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.run SET checkpoint = checkpoint + $2, attempts = CASE WHEN $2 > 0 THEN 0 ELSE attempts END WHERE id = $1
