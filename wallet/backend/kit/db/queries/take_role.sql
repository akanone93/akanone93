-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The role of a module, until the end of this transaction. The server refuses a role that the
-- signed-in part may not take.
SELECT set_config('role', $1, true)
