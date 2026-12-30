-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (extract(epoch FROM statement_timestamp()) * 1000)::bigint LIMIT 1
