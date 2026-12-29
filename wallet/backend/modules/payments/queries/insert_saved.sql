-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.saved_biller (id, party_id, biller_id, reference_ref, reference_hash,
    reference_masked, nickname_ref, reminders)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
ON CONFLICT (party_id, biller_id, reference_hash) WHERE NOT removed DO NOTHING
