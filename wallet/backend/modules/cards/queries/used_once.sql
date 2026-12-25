-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM cards.authorisation AS a WHERE a.card_id = $1 AND a.state <> 'refused'
LIMIT 1
