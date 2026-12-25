-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.wave SET state = $2 WHERE number = $1
