-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.run SET generation = generation + 1, quality = $2, report_hash = $3 WHERE id = $1
