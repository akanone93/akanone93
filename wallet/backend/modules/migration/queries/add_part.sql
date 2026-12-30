-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.part (run_id, object_type, upload, position, bytes, sealed)
VALUES ($1, $2, $3, $4, $5, $6)
