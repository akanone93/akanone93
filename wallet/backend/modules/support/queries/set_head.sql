-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.attachment SET kind = $2, media = $3, size = $4, sha256 = $5
WHERE id = $1 AND scan = 'uploading'
