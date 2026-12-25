-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM risk.silent_run AS s
    WHERE s.content_hash = $1 AND s.state = 'running' AND s.ready_at <= transaction_timestamp()),
    EXISTS (SELECT 1 FROM risk.release AS r WHERE r.content_hash = $1)
LIMIT 1
