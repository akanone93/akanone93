-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO transfer.payee (id, owner_party_id, kind, value_hash, target_party_id,
    target_wallet_id, external_ref, bank_code, masked, saved)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
ON CONFLICT (owner_party_id, value_hash) WHERE state <> 'removed' DO NOTHING
