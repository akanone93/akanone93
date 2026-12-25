-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.trusted_person (party_id, trusted_party_id, above_minor, currency, also, state)
VALUES ($1, $2, $3, $4, $5, 'invited')
RETURNING relation_id
