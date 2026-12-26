-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE operations.filter SET ended = true WHERE id = $1 AND owner = $2 AND NOT ended
