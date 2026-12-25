-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.suspicion_report SET state = $2, approved_by = $3 WHERE id = $1 AND state = 'prepared'
