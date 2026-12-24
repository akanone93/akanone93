-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.module, p.state, p.part_ref FROM consent.part AS p
WHERE p.request_id = $1::text::uuid ORDER BY p.module
LIMIT 100
