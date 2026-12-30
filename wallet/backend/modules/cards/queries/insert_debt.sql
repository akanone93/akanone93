-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.debt (id, card_id, holder, authorisation_id, source_ref, funding_ref,
    currency, amount_minor, remaining_minor, state, created_ms)
VALUES ($1::text::uuid, $2, $3, $4::text::uuid, $5, $6, $7, $8, $8, 'open', $9)
ON CONFLICT (source_ref) DO NOTHING
