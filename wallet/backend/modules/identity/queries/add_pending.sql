-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.pending_phone
    (session_id, device_id, phone_key, hardware_proof, approval_key, name, model, system, content)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
ON CONFLICT DO NOTHING
RETURNING device_id
