-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.hypercare SET sent = true WHERE day = to_date($1, 'YYYY-MM-DD')
