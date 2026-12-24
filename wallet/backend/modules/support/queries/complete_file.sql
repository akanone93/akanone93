-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.attachment SET scan = 'checking', completed_at = transaction_timestamp()
WHERE id = $1 AND scan = 'uploading'
