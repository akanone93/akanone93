-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A lift is an order of its own that ends the orders of its scope with a lower number; nothing
-- of an order is changed. The releases of the plugins are only added and ended.

CREATE INDEX stop_lift ON guard.stop (scope, n) WHERE restriction = 'lift';

GRANT INSERT ON guard.release TO wallet_guard;
GRANT UPDATE (ended) ON guard.release TO wallet_guard;
