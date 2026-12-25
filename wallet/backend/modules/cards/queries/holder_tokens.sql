-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.token AS t SET removal_unsent = true FROM cards.card AS c
WHERE c.id = t.card_id AND c.holder = $1 AND t.state <> 'removed'
