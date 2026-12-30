-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.commission_lines
    (movement_id, receiver, party, gross, net, paid_to_debt)
SELECT $1, k.receiver, k.party, k.gross, k.net, k.paid
FROM unnest($2::text[], $3::text[], $4::bigint[], $5::bigint[], $6::bigint[])
    AS k (receiver, party, gross, net, paid)
ORDER BY k.party, k.receiver
