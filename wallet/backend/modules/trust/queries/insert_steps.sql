-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.stop_step (party_id, stop_no, step, state, done_at)
SELECT $1, $2, s.step, CASE s.step WHEN 'message' THEN 'done' ELSE 'repeating' END,
    CASE s.step WHEN 'message' THEN transaction_timestamp() END
FROM unnest(ARRAY['payments', 'exits', 'sessions', 'cards', 'waiting', 'message']) AS s (step)
