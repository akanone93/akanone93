-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id FROM lending.loan AS l WHERE l.auto_state <> 'off'
    AND NOT EXISTS (SELECT 1 FROM lending.cancellation AS c
        WHERE c.loan_id = l.id AND c.state = 'open' AND l.auto_state = 'on')
ORDER BY l.id LIMIT $1
