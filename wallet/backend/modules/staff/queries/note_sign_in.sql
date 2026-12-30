-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE staff.person SET last_signed_in_at = transaction_timestamp() WHERE id = $1
