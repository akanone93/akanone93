-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT reason_code FROM movement.reversal WHERE movement_id = $1 LIMIT 1
