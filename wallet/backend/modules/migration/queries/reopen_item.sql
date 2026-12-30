-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.exception SET withdrawn = false, sent = false WHERE id = $1 AND withdrawn
