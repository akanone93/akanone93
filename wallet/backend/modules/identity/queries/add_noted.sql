-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.signal (kind, party_id, session_id, device_id, code, approval_id, ref)
VALUES ($1, $2, $3, $4, $5, $6, $7)
ON CONFLICT (kind, ref) WHERE ref IS NOT NULL DO NOTHING
