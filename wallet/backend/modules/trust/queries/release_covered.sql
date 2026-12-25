-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET scope_held = false
WHERE party_id = $1 AND scope_held AND currency = $2 AND above_minor >= $3 AND also <@ $4
