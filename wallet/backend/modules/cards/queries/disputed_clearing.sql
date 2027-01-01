-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.clearing_ref FROM cards.clearing AS c
JOIN cards.authorisation AS a ON a.id = c.authorisation_id
WHERE a.card_id = $1 AND a.movement_id = $2 AND c.connector = $3
ORDER BY c.amount_minor DESC, c.clearing_ref LIMIT 1
