-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO settlement.reserve_item (batch_id, counterparty, currency, amount, release_on)
VALUES ($1, $2, $3, $4, ($5::text)::date + $6::integer)
