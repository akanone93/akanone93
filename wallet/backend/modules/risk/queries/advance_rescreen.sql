-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.rescreen SET position = $3, done = $4 WHERE list = $1 AND version = $2
