-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.held_decision (item_id, decider, second, allowed, evidence, until)
VALUES ($1, $2, $3, $4, $5, transaction_timestamp() + make_interval(secs => $6::integer))
ON CONFLICT (item_id) DO NOTHING
RETURNING item_id
