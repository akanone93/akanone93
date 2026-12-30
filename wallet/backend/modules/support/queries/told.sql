-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.attachment SET told_at = transaction_timestamp() WHERE id = ANY ($1)
