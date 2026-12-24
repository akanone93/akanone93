-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.script, n.given, n.fathers, n.grandfathers, n.family, n.display, n.preferred,
    n.verified, n.source
FROM party.name AS n WHERE n.party_id = $1 ORDER BY n.script
LIMIT 2
