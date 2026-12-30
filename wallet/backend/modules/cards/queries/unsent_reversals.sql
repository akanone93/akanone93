-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.connector, r.reversal_ref, a.movement_id, r.amount_minor, a.currency
FROM cards.reversal AS r JOIN cards.authorisation AS a ON a.id = r.authorisation_id
WHERE NOT r.sent LIMIT 200
