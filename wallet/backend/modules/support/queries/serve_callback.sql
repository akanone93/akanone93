-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.callback AS c SET state = 'done'
WHERE c.party_id = $1 AND c.state = 'requested'
