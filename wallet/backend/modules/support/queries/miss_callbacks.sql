-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.callback AS c SET state = 'missed', priority = 'high'
WHERE c.state = 'requested' AND c.wanted_to <= $1
RETURNING c.id, c.party_id
