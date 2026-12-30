-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.mode_change SET state = $3 WHERE run_id = $1 AND attempt = $2
