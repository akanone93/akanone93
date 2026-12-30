-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.figure SET value = 0 WHERE run_id = $1 AND phase = $2
