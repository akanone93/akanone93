-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- One answer holds at most 1 MiB.
SELECT list FROM identity.signed_list WHERE n >= $1 ORDER BY n LIMIT 14
