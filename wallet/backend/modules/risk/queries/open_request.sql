-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM risk.information_request WHERE case_id = $1 AND state = 'asked' LIMIT 1
