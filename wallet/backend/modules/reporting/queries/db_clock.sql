-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT (extract(epoch FROM clock_timestamp()) * 1000000)::bigint LIMIT 1
