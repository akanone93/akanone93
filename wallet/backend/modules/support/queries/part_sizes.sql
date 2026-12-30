-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.position, p.bytes FROM support.part AS p WHERE p.attachment_id = $1 ORDER BY p.position LIMIT 32
