-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT EXISTS (SELECT FROM migration.match AS m
    WHERE m.run_id = $1 AND m.generation = $2 AND m.state = 'linked' AND m.party_id = $3)
LIMIT 1
