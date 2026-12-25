-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.attachment (id, conversation_id, upload_key, scan)
VALUES ($1, $2, $3, 'uploading')
