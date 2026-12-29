-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT count(*) FROM lending.reschedule AS r WHERE r.loan_id = $1 LIMIT 1
