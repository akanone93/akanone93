-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.attachment SET scan = $2, scanned_sha256 = $3, finding = $4
WHERE id = $1 AND scan = 'checking'
