-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet_id, owner_ref, was_restricted FROM wallet.party_deceased($1, $2)
)
SELECT d.wallet_id, d.owner_ref, d.was_restricted FROM done AS d
