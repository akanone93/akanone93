-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.dispute AS d SET (evidence, dispute_ref, state, position, deadline_ms,
    ended_ms, reminded, unsent, credit, credit_movement, back, chargeback) =
    (SELECT n.evidence, n.dispute_ref, n.state, n.position, n.deadline_ms, n.ended_ms,
    n.reminded, n.unsent, n.credit, n.credit_movement, n.back, n.chargeback
    FROM jsonb_populate_record(d, $2::text::jsonb) AS n)
WHERE d.id = $1::text::uuid
