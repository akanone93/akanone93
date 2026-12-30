-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.content FROM support.part AS p
WHERE p.attachment_id = $1 AND p.position = $2
LIMIT 1
