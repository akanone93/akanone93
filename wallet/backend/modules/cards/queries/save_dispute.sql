-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.dispute AS d (id, card_id, connector, movement_id, amount_minor,
    currency, reason, answers, evidence, dispute_ref, state, position, raised_ms, deadline_ms,
    ended_ms, reminded, unsent, credit, credit_movement, back, chargeback)
SELECT n.id, n.card_id, n.connector, n.movement_id, n.amount_minor, n.currency, n.reason,
    n.answers, n.evidence, n.dispute_ref, n.state, n.position, n.raised_ms, n.deadline_ms,
    n.ended_ms, n.reminded, n.unsent, n.credit, n.credit_movement, n.back, n.chargeback
FROM jsonb_populate_record(NULL::cards.dispute, $1::text::jsonb) AS n
