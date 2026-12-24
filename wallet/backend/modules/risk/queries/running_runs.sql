-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT version_id, rules, mandatory FROM risk.silent_run
WHERE state = 'running' ORDER BY version_id LIMIT $1
