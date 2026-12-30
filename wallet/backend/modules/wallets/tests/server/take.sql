-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- One more on the counter of the test, unless it is full.
UPDATE wallet.test_counter SET used = used + 1 WHERE used < most RETURNING used
