-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.online_approval (id, card_id, connector, approval_ref, content,
    amount_minor, currency, merchant_ref, statement, expires_ms, state, fallback, sent)
SELECT n.id, n.card_id, n.connector, n.approval_ref, sha256(convert_to($2, 'UTF8')),
    n.amount_minor, n.currency, n.merchant_ref, n.statement, n.expires_ms, n.state, n.fallback,
    n.sent
FROM jsonb_populate_record(NULL::cards.online_approval, $1::text::jsonb) AS n
