-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.run SET checkpoint = checkpoint + $2 WHERE id = $1
