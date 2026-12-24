-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT m.run_id, m.generation, m.state, m.candidates, m.attributes, coalesce(m.party_id, '')
FROM migration.match AS m WHERE m.id = $1
LIMIT 1
