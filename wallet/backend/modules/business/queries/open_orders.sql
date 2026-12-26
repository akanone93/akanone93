-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id::text FROM business.orders WHERE NOT handed AND state IN ('approved', 'declined', 'expired', 'withdrawn') AND (execute_on IS NULL OR state <> 'approved' OR execute_on <= $1::text::date) ORDER BY created_at LIMIT 100
