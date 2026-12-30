-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.run SET state = 'approved', approved_by = $2,
    approved_digest = migration.files_digest(id) WHERE id = $1
