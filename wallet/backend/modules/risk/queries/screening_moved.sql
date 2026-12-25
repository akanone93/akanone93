-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM risk.screen_due AS d WHERE d.party = $2 AND NOT d.done)
    OR EXISTS (SELECT 1 FROM risk.screening AS s, risk.screening AS mine
        WHERE mine.id = $1 AND s.subject = $2 AND s.at > mine.at)
LIMIT 1
