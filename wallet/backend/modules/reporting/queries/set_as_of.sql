-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT (extract(epoch FROM as_of) * 1000)::bigint FROM report.data_set WHERE code = $1 LIMIT 1
