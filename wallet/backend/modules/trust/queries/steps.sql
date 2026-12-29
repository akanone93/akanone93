-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT step, state, done_at, count FROM trust.stop_step
WHERE party_id = $1 AND stop_no = $2
ORDER BY array_position(ARRAY['payments', 'exits', 'sessions', 'cards', 'waiting', 'message'], step)
LIMIT 6
