-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The later of the two clocks: the setting and what the PIN service said.
UPDATE identity.recovery SET state = 'waiting',
    wait_until = greatest(transaction_timestamp() + make_interval(secs => $2::integer), $3::timestamptz)
WHERE id = $1 AND state = 'proving'
RETURNING wait_until
