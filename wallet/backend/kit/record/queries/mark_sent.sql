-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE {module}.kit_chains SET sent = $2 WHERE chain = $1 AND sent < $2 AND seq >= $2
