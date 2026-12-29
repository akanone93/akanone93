-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Keeps a stop order as it was taken; one that is kept is not written again.
INSERT INTO {module}.kit_orders
    (n, statement, taken_ms, lift_of, first_signer, first_signature, second_signer, second_signature)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (n) DO NOTHING
