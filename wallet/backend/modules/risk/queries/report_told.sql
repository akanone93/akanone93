-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.suspicion_report SET told_half = true, told_most = told_most OR $2 WHERE id = $1
