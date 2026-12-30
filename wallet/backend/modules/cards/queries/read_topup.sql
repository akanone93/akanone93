-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT t.holder, t.wallet, t.currency, t.amount_minor, t.fee_minor, t.state
FROM cards.topup AS t WHERE t.id = $1::text::uuid LIMIT 1
