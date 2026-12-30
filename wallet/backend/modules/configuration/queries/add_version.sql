-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.document_version
    (id, release_id, kind, name, schema_version, content, base_version, created_by, reason)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
