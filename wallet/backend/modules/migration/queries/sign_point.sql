-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.launch_signature (institution, point, role, proof_hash, signed_by)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING
