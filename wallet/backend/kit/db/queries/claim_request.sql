-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Takes the key for this request, or gives no row if it is taken. While another transaction has
-- it, this one waits for $1 milliseconds; afterwards the usual time-out $7 holds again.
WITH patience AS MATERIALIZED (SELECT set_config('lock_timeout', $1, true) AS milliseconds)
INSERT INTO {module}.kit_requests (key, principal, op, content, kept_until)
SELECT $2, $3, $4, $5, CASE WHEN $6 THEN NULL ELSE transaction_timestamp() + interval '7 days' END
FROM patience
WHERE patience.milliseconds IS NOT NULL
ON CONFLICT (key, principal, op) DO NOTHING
RETURNING set_config('lock_timeout', $7, true)
