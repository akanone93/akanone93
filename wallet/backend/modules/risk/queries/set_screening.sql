-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.screening SET state = $2, list_versions = $3, hits = $4 WHERE id = $1
