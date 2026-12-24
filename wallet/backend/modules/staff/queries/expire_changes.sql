-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT x.id FROM staff.expire_changes() AS x (id))
SELECT c.id, c.kind, c.class, c.digest, c.prepared_by
FROM done AS d JOIN staff.change AS c ON c.id = d.id
