-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.application SET state = $2, reason = $3, party_id = $4, device = $5,
    screening = $6, two_person = $7, identity_hash = $8, token_hash = $9, pin_set = $10,
    device_registered = $11, decided_by = $12, wallet_ref = $13, level_set = $14, queued = $15
WHERE id = $1
