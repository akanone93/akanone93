-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.movement_id FROM support.deceived_payment AS p WHERE p.dispute_id = $1
ORDER BY p.movement_id LIMIT 60
