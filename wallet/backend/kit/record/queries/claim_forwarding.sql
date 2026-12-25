-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO {module}.kit_forwarding AS f (one, holder, until)
VALUES (true, $1, clock_timestamp() + interval '30 seconds')
ON CONFLICT (one) DO UPDATE SET holder = $1, until = clock_timestamp() + interval '30 seconds'
WHERE f.holder = $1 OR f.until < clock_timestamp()
