-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO settlement.counterparty (counterparty, currency, agreement_id, party_id, account_id)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT (counterparty, currency) DO NOTHING
