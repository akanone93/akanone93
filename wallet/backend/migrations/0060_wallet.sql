-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Wallets: owners, holders, numbers, restrictions and the link of holds to wallets
-- (WAL-001 to WAL-043). No balance is stored here; the ledger keeps the only one.
--
-- No role writes a table of this schema. Every change goes through a function that checks first
-- and answers with an outcome. A payment locks its wallets FOR SHARE and a restriction locks
-- its wallet FOR UPDATE, so one of the two comes first as a whole.
SELECT kit.add_module('wallet');
SELECT kit.add_part('engine', '{ledger,wallet}', '{}');

CREATE TABLE wallet.wallet (
    id uuid PRIMARY KEY,
    kind text NOT NULL,
    purpose text NOT NULL,
    owner_ref text NOT NULL CHECK (owner_ref ~ '^(pty|agt|mer|biz|grp)_[0-9a-hjkmnp-tv-z]{26}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    -- Never given again, because no wallet is ever removed (WAL-005). Twelve digits, or ten to
    -- sixteen, with two check digits by ISO 7064 MOD 97-10.
    number text NOT NULL UNIQUE
        CHECK (number ~ '^[1-9][0-9]{9,15}$' AND mod(number::numeric, 97) = 1),
    state text NOT NULL CHECK (state IN ('pending', 'active', 'closed')),
    signing text NOT NULL CHECK (signing IN ('single', 'any_one', 'all')),
    account_id uuid UNIQUE,
    open_key uuid NOT NULL UNIQUE,
    opening_class text NOT NULL CHECK (opening_class ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    opening_hash bytea NOT NULL CHECK (length(opening_hash) = 32),
    opened_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    activated_at timestamptz,
    closed_at timestamptz,
    etag bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    CONSTRAINT wallet_kind_purpose CHECK (
        (kind = 'customer' AND purpose IN ('main', 'extra', 'joint', 'child')
            AND left(owner_ref, 4) = 'pty_')
        OR (kind = 'merchant' AND purpose = 'main' AND left(owner_ref, 4) = 'mer_')
        OR (kind = 'company' AND purpose IN ('main', 'extra') AND left(owner_ref, 4) = 'biz_')
        OR (kind = 'group' AND purpose = 'group' AND left(owner_ref, 4) = 'grp_')
        OR (kind = 'agent_float' AND purpose = 'float' AND left(owner_ref, 4) = 'agt_')),
    CONSTRAINT wallet_signing CHECK ((purpose = 'joint') = (signing <> 'single'))
);
-- One wallet where §15.1 allows one, also when two openings arrive together (WAL-002).
CREATE UNIQUE INDEX wallet_one ON wallet.wallet (owner_ref, kind, purpose, currency)
    WHERE purpose IN ('main', 'group', 'float') AND state <> 'closed';
CREATE INDEX wallet_by_owner ON wallet.wallet (owner_ref, opened_at, id);
CREATE INDEX wallet_pending ON wallet.wallet (opened_at) WHERE state = 'pending';
SELECT kit.keep('wallet.wallet', 'state');

CREATE TABLE wallet.holder (
    wallet_id uuid NOT NULL REFERENCES wallet.wallet (id),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    holder_right text NOT NULL CHECK (holder_right IN ('owner', 'joint_holder', 'guardian')),
    relation_id text CHECK (relation_id ~ '^rel_[0-9a-hjkmnp-tv-z]{26}$'),
    state text NOT NULL CHECK (state IN ('asked', 'active', 'declined', 'ended')),
    accepted_at timestamptz,
    ended_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (wallet_id, party_id),
    CONSTRAINT holder_guardian_has_relation
        CHECK (holder_right <> 'guardian' OR relation_id IS NOT NULL)
);
CREATE INDEX holder_by_party ON wallet.holder (party_id);
SELECT kit.keep('wallet.holder', 'state');

CREATE TABLE wallet.restriction (
    id uuid PRIMARY KEY,
    wallet_id uuid NOT NULL REFERENCES wallet.wallet (id),
    source text NOT NULL CHECK (source IN ('staff', 'risk', 'order', 'party', 'guardian',
        'dormancy', 'closing', 'service', 'provider')),
    -- The side `amount` is not built; it is refused, not ignored.
    side text NOT NULL CHECK (side IN ('outgoing', 'incoming', 'both')),
    reason_code text NOT NULL CHECK (reason_code ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    reason_class text NOT NULL CHECK (reason_class ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    order_ref text CHECK (order_ref ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    starts_at timestamptz NOT NULL,
    ends_at timestamptz,
    review_on date,
    set_by text NOT NULL,
    lifted_by text,
    second_by text,
    change_ref text,
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'lifted')),
    cause_id uuid NOT NULL,
    CONSTRAINT restriction_review
        CHECK (source NOT IN ('staff', 'risk', 'order') OR review_on IS NOT NULL),
    CONSTRAINT restriction_order
        CHECK (source NOT IN ('risk', 'order') OR order_ref IS NOT NULL),
    -- A suspicion is never told (WAL-035).
    CONSTRAINT restriction_quiet CHECK (source <> 'risk' OR reason_class = 'under_review'),
    CONSTRAINT restriction_lifted CHECK ((state = 'lifted') = (lifted_by IS NOT NULL)),
    -- Two different people release what a person has blocked (WAL-032).
    CONSTRAINT restriction_two CHECK (state <> 'lifted' OR source NOT IN ('staff', 'risk', 'order')
        OR (second_by IS NOT NULL AND change_ref IS NOT NULL AND second_by <> lifted_by
            AND lifted_by ~ '^stf_' AND second_by ~ '^stf_'))
);
CREATE INDEX restriction_active ON wallet.restriction (wallet_id) WHERE state = 'active';
SELECT kit.keep('wallet.restriction', 'state');

CREATE TABLE wallet.hold (
    hold_id uuid PRIMARY KEY,
    wallet_id uuid NOT NULL REFERENCES wallet.wallet (id),
    reason_code text NOT NULL CHECK (reason_code IN ('payment', 'card', 'review', 'closing')),
    cause_id uuid NOT NULL
);
CREATE INDEX hold_by_wallet ON wallet.hold (wallet_id);
SELECT kit.keep('wallet.hold', 'history');

-- The keys of changes that the ledger has carried out: a repeat is not checked again, so that
-- it never answers "refused" for what was done.
CREATE TABLE wallet.carried (
    operation text NOT NULL CHECK (operation IN ('hold', 'post')),
    module text NOT NULL,
    key text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (operation, module, key)
);
SELECT kit.keep('wallet.carried', 'history');

-- The owner, the currency and the number never change (WAL-010), whoever writes.
CREATE FUNCTION wallet.keep_owner() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.id, NEW.kind, NEW.purpose, NEW.owner_ref, NEW.currency, NEW.number, NEW.open_key,
            NEW.opening_class, NEW.opening_hash, NEW.opened_at)
        IS DISTINCT FROM (OLD.id, OLD.kind, OLD.purpose, OLD.owner_ref, OLD.currency, OLD.number,
            OLD.open_key, OLD.opening_class, OLD.opening_hash, OLD.opened_at)
        OR (OLD.account_id IS NOT NULL AND NEW.account_id IS DISTINCT FROM OLD.account_id)
        OR (OLD.state = 'closed' AND NEW.state <> 'closed')
    THEN
        RAISE EXCEPTION 'a wallet never changes its owner' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER wallet_keep_owner BEFORE UPDATE ON wallet.wallet
    FOR EACH ROW EXECUTE FUNCTION wallet.keep_owner();
ALTER TABLE wallet.wallet ENABLE ALWAYS TRIGGER wallet_keep_owner;

-- No wallet stands without its account at the end of a transaction (WAL-001).
CREATE FUNCTION wallet.need_account() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM wallet.wallet WHERE id = NEW.id AND account_id IS NULL) THEN
        RAISE EXCEPTION 'a wallet without an account' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER wallet_need_account AFTER INSERT ON wallet.wallet
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION wallet.need_account();
ALTER TABLE wallet.wallet ENABLE ALWAYS TRIGGER wallet_need_account;

REVOKE INSERT, UPDATE, DELETE ON wallet.wallet, wallet.holder, wallet.restriction, wallet.hold,
    wallet.carried FROM wallet_write;
