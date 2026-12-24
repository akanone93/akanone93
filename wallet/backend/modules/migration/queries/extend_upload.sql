-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.upload SET received = $4, parts = parts + 1, done = $5
WHERE run_id = $1 AND object_type = $2 AND upload = $3
