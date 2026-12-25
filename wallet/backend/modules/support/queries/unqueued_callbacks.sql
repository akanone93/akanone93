-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.party_id, c.wanted_from, c.wanted_to, c.topic
FROM support.callback AS c WHERE c.state = 'requested' AND c.queued_at IS NULL
ORDER BY c.wanted_from LIMIT 100
