-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.activation_change SET change_id = NULL WHERE release_id = $1 AND change_id = $2
