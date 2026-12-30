-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.export SET state = 'delivered', manifest_hash = $2, files = $3
WHERE id = $1 AND state = 'started'
