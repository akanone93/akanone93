-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.approval_proof (approval_id, device_id, sealed)
VALUES ($1, $2, $3) ON CONFLICT (approval_id, device_id) DO NOTHING
