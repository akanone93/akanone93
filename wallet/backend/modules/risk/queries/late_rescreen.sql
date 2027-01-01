-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Whether a comparison with a new list runs for longer than the time that is given (RSK-064).
SELECT EXISTS (SELECT FROM risk.rescreen AS r
    WHERE NOT r.done AND r.started_at < now() - $1::bigint * interval '1 second')
LIMIT 1
