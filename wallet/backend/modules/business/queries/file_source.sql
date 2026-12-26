-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT caller, key FROM business.upload WHERE file_id = $1)
SELECT d.caller, d.key FROM done AS d
