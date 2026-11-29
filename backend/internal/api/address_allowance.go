// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import "context"

// The address allowance (SRV-065, ADR-0114). A call made without a verified
// credential — a public call, or a call refused for its credential — counts
// against its client address, so no address can flood the API or guess
// credentials. A call whose credential is verified counts against its
// principal, device or phone instead and not against its address, so the
// people behind one address (an office behind one NAT) do not share one
// allowance.
//
// AddressAllowance, at the front of the chain, puts the allowance in the
// call's context; the authentication interceptors mark a call verified once
// its own allowance has passed, or charge its address when they refuse it;
// SettleAddress, the last Before interceptor, charges a call that nobody
// verified, so a chain without authentication counts every call.

// allowanceKey is the context key of a call's address allowance.
type allowanceKey struct{}

// allowance is one call's address allowance: how to charge it, and whether
// the call was verified or already charged.
type allowance struct {
	charge   func(context.Context) error
	verified bool
	charged  bool
}

// AddressAllowance is the interceptor that gives each call its address's
// allowance: limit calls a minute for the address addressOf names, counted
// by limiter when the call is charged.
func AddressAllowance(limiter RateLimiter, limit int64, addressOf func(Call) string) Around {
	return func(ctx context.Context, c Call, next func(context.Context) error) error {
		key := "rate:address:" + addressOf(c)
		return next(context.WithValue(ctx, allowanceKey{}, &allowance{charge: func(ctx context.Context) error {
			retry, err := limiter.Allow(ctx, key, limit)
			if err != nil && retry > 0 {
				c.ResponseHeader.Set("Retry-After", retryAfterHeader(retry))
			}
			return err
		}}))
	}
}

// SettleAddress charges the address of a call that no authentication
// verified or charged: a public call, or any call of a chain without
// authentication.
func SettleAddress() Around {
	return func(ctx context.Context, _ Call, next func(context.Context) error) error {
		if err := chargeAddress(ctx); err != nil {
			return err
		}
		return next(ctx)
	}
}

// chargeAddress counts the call against its client address, once. It does
// nothing for a verified call or a chain without an address allowance.
func chargeAddress(ctx context.Context) error {
	a, ok := ctx.Value(allowanceKey{}).(*allowance)
	if !ok || a.verified || a.charged {
		return nil
	}
	a.charged = true
	return a.charge(ctx)
}

// markVerified records that the call's credential was verified and its own
// allowance charged, so its address is not.
func markVerified(ctx context.Context) {
	if a, ok := ctx.Value(allowanceKey{}).(*allowance); ok && !a.charged {
		a.verified = true
	}
}

// refusedFor charges a call refused for its credential to its address, and
// returns the refusal; once the address has spent its allowance, that is
// said instead, with when to retry.
func refusedFor(ctx context.Context, err error) error {
	if spent := chargeAddress(ctx); spent != nil {
		return spent
	}
	return err
}
