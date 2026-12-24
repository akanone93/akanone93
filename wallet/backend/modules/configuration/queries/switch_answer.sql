-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT hash, answer FROM config.switch_answer WHERE intent = $1
LIMIT 1
