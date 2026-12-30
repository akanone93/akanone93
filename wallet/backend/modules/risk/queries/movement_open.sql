-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM risk.screening AS s
    WHERE s.movement = $1 AND s.state IN ('requested', 'unclear', 'match'))
LIMIT 1
