-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.score_view SET state = 'failed'
WHERE caller = $1 AND key = $2 AND state = 'asked'
