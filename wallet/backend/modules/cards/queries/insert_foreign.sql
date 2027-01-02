-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.foreign_payment (connector, clearing_ref, card_id, holder, authorisation_id,
    amount_currency, amount_minor, currency, billing_minor, fee_minor, rate, reference, cleared_ms)
VALUES ($1, $2, $3, $4, $5::text::uuid, $6, $7, $8, $9, $10, $11, 'due', $12)
