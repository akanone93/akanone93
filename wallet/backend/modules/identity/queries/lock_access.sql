-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Lock order: access, device, session.
SELECT state FROM identity.access WHERE party_id = ANY($1) ORDER BY party_id FOR SHARE
