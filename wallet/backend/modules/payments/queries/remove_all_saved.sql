-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.saved_biller SET removed = true WHERE party_id = $1 AND NOT removed
