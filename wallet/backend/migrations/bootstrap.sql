-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Run once by the administrator of the database server, before the first migration. The runner
-- signs in as wallet_owner, which owns the database and every object in it and creates the roles
-- of modules and parts. It is no superuser. No serving part ever holds this sign-in.

CREATE ROLE wallet_owner LOGIN CREATEROLE NOSUPERUSER NOCREATEDB NOREPLICATION NOBYPASSRLS;
