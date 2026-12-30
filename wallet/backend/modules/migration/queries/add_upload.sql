-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.upload (run_id, object_type, upload, version, size, sha256, received, parts, done)
VALUES ($1, $2, $3, $4, $5, $6, $7, 1, $8)
