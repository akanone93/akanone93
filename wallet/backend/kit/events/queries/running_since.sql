-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The begin of the oldest change of {module} that is still under way, or else this moment. The events of a
-- change carry the time of its begin and appear with its end. Every change of a module comes
-- from sessions of its own sign-in, which see each other here.
SELECT coalesce(min(a.xact_start), clock_timestamp()) FROM pg_catalog.pg_stat_activity AS a
WHERE a.datname = current_database() AND a.usename = session_user AND a.pid <> pg_backend_pid()
LIMIT 1
