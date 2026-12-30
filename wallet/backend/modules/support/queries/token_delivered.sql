-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS (
    UPDATE support.dispute SET state = 'closed', result = 'delivered', step_by = 'payments',
        step_reason = 'delivered'
    WHERE movement_id = $1 AND kind = 'not_delivered' AND round = 0
        AND state IN ('opened', 'collecting', 'waiting_other_side', 'deciding')
    RETURNING id)
INSERT INTO support.dispute_outbox (dispute_id, kind, code)
SELECT d.id, 'withdraw', 'delivered' FROM done AS d
