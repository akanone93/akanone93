-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id, a.scan, a.kind, a.media, a.size, a.sha256 FROM support.attachment AS a
WHERE a.conversation_id = $1 AND a.upload_key = $2 LIMIT 1
