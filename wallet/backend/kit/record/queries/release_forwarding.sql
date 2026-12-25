-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE {module}.kit_forwarding SET until = clock_timestamp() WHERE one AND holder = $1
