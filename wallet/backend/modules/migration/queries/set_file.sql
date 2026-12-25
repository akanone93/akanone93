-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.file (run_id, object_type, version, reference, sha256, size)
VALUES ($1, $2, $3, $4, decode($5, 'hex'), $6)
ON CONFLICT (run_id, object_type) DO UPDATE SET version = excluded.version,
    reference = excluded.reference, sha256 = excluded.sha256, size = excluded.size
