-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, intent_hash FROM config.release WHERE intent = $1 LIMIT 1
