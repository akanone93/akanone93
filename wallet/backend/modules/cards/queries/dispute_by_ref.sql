-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id::text FROM cards.dispute AS d WHERE d.connector = $1 AND d.dispute_ref = $2 LIMIT 1
