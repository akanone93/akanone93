-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT id FROM report.run
WHERE request_digest = $1 AND state IN ('queued', 'running', 'ready')
LIMIT 1
