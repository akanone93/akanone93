-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.exception SET withdrawn = true, sent = false WHERE run_id = $1 AND NOT withdrawn
