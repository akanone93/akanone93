-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A key that was ever known is never added again, for nobody.
INSERT INTO identity.device_key
    (thumbprint, public_key, kind, device_id, party_id, hardware_proof, enrolment)
VALUES ($1, $2, $3, $4, $5, $6, $7)
ON CONFLICT DO NOTHING
RETURNING thumbprint
