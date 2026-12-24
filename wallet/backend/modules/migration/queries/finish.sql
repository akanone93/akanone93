-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.run SET state = 'finished' WHERE id = $1 AND state = 'accepted'
