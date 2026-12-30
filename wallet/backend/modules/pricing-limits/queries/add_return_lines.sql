-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.return_lines
    (return_id, movement_id, receiver, gross, net, taken_now, owed)
SELECT $1, $2, k.receiver, k.gross, k.net, k.taken, k.owed
FROM unnest($3::text[], $4::bigint[], $5::bigint[], $6::bigint[], $7::bigint[])
    AS k (receiver, gross, net, taken, owed)
ORDER BY k.receiver
