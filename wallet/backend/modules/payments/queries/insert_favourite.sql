-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.favourite (id, party_id, number_ref, number_hash, number_masked,
    nickname_ref, operator_code)
VALUES ($1, $2, $3, $4, $5, $6, $7)
ON CONFLICT (party_id, number_hash) WHERE NOT removed DO NOTHING
