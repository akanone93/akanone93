-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT position, sealed FROM business.upload_part
    WHERE caller = $1 AND key = $2)
SELECT d.position, d.sealed FROM done AS d ORDER BY d.position
