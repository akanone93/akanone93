-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.number FROM agents.card_handout AS c
JOIN agents.outlet AS o ON o.outlet_id = c.outlet_id WHERE c.handout_id::text = $1
LIMIT 1
