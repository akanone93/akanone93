-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The program `engine` holds the module `settlement` (architecture.md 4): a cut-off books in the
-- ledger in the transaction in which it closes the batch, so both have the same sign-in.

SELECT kit.add_part('engine', '{settlement}', '{}');
