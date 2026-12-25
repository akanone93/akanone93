-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.number, c.owner, c.party_id, c.source, c.category, c.movement_id, c.state,
    c.level, c.received_at, c.due, c.unit, c.outcome, c.assignee IS NOT NULL, c.about_staff,
    c.about_team
FROM support.complaint AS c WHERE c.id = $1 LIMIT 1
