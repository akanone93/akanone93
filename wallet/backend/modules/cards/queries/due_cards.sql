-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id FROM cards.card AS c
WHERE (c.state IN ('requested', 'approved', 'sent') OR c.state_unsent OR c.controls_unsent
        OR c.fee_state IN ('reserved', 'releasing')
        OR (c.state IN ('active', 'frozen', 'blocked') AND c.expiry_month <= $1)
        OR (c.state = 'active' AND c.form = 'single_use'))
    AND c.id > $2
ORDER BY c.id LIMIT 200
