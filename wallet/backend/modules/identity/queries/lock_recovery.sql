-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- After access, device and session.
SELECT state FROM identity.recovery WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE
