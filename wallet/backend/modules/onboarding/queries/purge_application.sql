-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.application SET phone = NULL, phone_hash = NULL, phone_masked = NULL,
    device = NULL, party_id = NULL, identity_hash = NULL, token_hash = NULL,
    place = NULL, bank_hash = NULL, bank_ref = NULL, acting_party = NULL, purged = true
WHERE id = $1
