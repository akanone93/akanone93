-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.device_key (thumbprint, public_key, kind, device_id, party_id, enrolment)
VALUES ($1, $2, 'approval', $3, $4, $5)
ON CONFLICT DO NOTHING
RETURNING thumbprint
