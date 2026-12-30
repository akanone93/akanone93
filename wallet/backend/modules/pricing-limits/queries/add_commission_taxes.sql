-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.commission_taxes (movement_id, receiver, code, account, amount)
SELECT $1, k.receiver, k.code, k.account, k.amount
FROM unnest($2::text[], $3::text[], $4::text[], $5::bigint[])
    AS k (receiver, code, account, amount)
