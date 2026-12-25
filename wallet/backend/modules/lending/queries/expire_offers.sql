-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS (
    UPDATE lending.application AS a SET state = 'expired'
    WHERE a.id IN (SELECT b.id FROM lending.application AS b
        JOIN lending.offer AS o ON o.application_id = b.id
        WHERE b.state = 'offered' AND NOT o.void
            AND o.valid_until <= transaction_timestamp()
            AND o.version = (SELECT max(n.version) FROM lending.offer AS n
                WHERE n.application_id = b.id)
            AND ($1 = '' OR b.id = $1)
        LIMIT $2)
    AND a.state = 'offered'
    RETURNING a.id)
SELECT lending.release(d.id) FROM done AS d
