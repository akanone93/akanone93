-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.closure_step (closure_id, position, step, key)
SELECT $1, u.n, (ARRAY['wallets', 'cards', 'others', 'sessions', 'party', 'deletion'])[u.n], u.key
FROM unnest($2::uuid[]) WITH ORDINALITY AS u (key, n)
