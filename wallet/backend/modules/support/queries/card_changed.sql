-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH found AS (
    SELECT d.id FROM support.dispute AS d WHERE d.card_dispute_ref = $1 AND d.state <> 'closed'
        AND NOT EXISTS (SELECT 1 FROM support.case_step AS s
            WHERE s.subject_id = d.id AND s.step = 'card_changed' AND s.reason = $2)),
noted AS (
    INSERT INTO support.case_step (subject_id, subject_kind, step, actor, reason)
    SELECT f.id, 'dispute', 'card_changed', 'cards', $2 FROM found AS f)
INSERT INTO support.dispute_outbox (dispute_id, kind, code)
SELECT f.id, 'queue', 'card_changed' FROM found AS f
