-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- At most as many rows as a source tree has migrations.
SELECT number, name, hash FROM {module}.kit_applied_migrations() ORDER BY number LIMIT 10000
