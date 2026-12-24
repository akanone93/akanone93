-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.release (version, content_hash, rules, mandatory, author, first_signer,
    first_signature, second_signer, second_signature, basis, reason)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
