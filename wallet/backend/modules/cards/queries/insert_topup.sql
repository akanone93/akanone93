-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.topup (id, holder, wallet, currency, amount_minor, fee_minor, state)
VALUES ($1::text::uuid, $2, $3, $4, $5, $6, 'prepared')
