-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.clearing (connector, clearing_ref, content, card_id, authorisation_id,
    amount_minor, on_hold_minor, release_minor, state)
SELECT $1, $2, sha256(convert_to($3, 'UTF8')), n.card_id, n.authorisation_id, n.amount_minor,
    n.on_hold_minor, n.release_minor,
    CASE WHEN n.amount_minor = 0 THEN 'booked' ELSE 'due' END
FROM jsonb_populate_record(NULL::cards.clearing, $4::text::jsonb) AS n
