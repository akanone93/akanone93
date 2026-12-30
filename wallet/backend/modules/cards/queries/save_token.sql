-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.token AS t (connector, token_ref, card_id, wallet_kind,
    device_label_code, state, position, removal_unsent)
SELECT n.connector, n.token_ref, n.card_id, n.wallet_kind, n.device_label_code, n.state,
    n.position, n.removal_unsent
FROM jsonb_populate_record(NULL::cards.token, $1::text::jsonb) AS n
ON CONFLICT (connector, token_ref) DO UPDATE SET card_id = excluded.card_id,
    state = excluded.state, position = excluded.position,
    removal_unsent = excluded.removal_unsent
