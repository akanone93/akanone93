-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT version, rules, mandatory, author, first_signer, first_signature, second_signer,
    second_signature, basis, reason
FROM risk.release ORDER BY version DESC LIMIT 1
