-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE {module}.items AS i SET amount = i.amount + 1 WHERE i.label = $1
