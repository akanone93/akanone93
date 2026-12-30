-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The keys of tokens that the owners have told, ended ones too.
SELECT t.owner, t.name, t.public, t.ended FROM {module}.kit_copy_tokens AS t ORDER BY t.owner, t.name
