-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.application SET assisted_by = $2, outlet = $3, place = $4, assisted_device = $5,
    handover_until = date_trunc('milliseconds', transaction_timestamp())
        + $6::bigint * interval '1 millisecond'
WHERE id = $1
RETURNING (extract(epoch FROM handover_until) * 1000)::bigint
