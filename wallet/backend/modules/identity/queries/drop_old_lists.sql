-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Kept twice as long as an end can matter, so that a part that was away finds one to go on
-- from.
DELETE FROM identity.signed_list WHERE made_at < statement_timestamp() - interval '20 minutes'
