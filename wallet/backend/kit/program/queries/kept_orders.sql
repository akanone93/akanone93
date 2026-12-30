-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The kept orders in their order.
SELECT o.n, o.statement, o.taken_ms, o.lift_of, o.first_signer, o.first_signature, o.second_signer,
    o.second_signature
FROM {module}.kit_orders AS o ORDER BY o.n
