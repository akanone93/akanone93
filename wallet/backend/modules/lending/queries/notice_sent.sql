-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE lending.notice SET sent = true
WHERE application_id = $1 AND version = $2 AND NOT sent
