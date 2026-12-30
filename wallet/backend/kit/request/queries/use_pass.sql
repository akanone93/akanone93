-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Notes the use of a pass, or gives no row if it was noted before. A pass that another
-- transaction is noting at this moment is waited for.
INSERT INTO {module}.kit_passes (session, nonce, op, key, until)
VALUES ($1, $2, $3, $4, greatest($5, transaction_timestamp() + interval '2 minutes'))
ON CONFLICT (session, nonce, op) DO NOTHING
