// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strconv"
	"time"
)

// Bounds of a download's waits for the server's request limit.
const (
	// objectWait is the wait of a 429 that does not say how long.
	objectWait = 5 * time.Second
	// maxObjectWait is the longest wait accepted: the server counts by the
	// minute, so a longer one is not its request limit.
	maxObjectWait = 5 * time.Minute
	// maxObjectWaits bounds the waits of one download.
	maxObjectWaits = 10
)

// object downloads the stored object of a kind ("assets", "bundles") by its
// SHA-256, at most limit bytes and one more, so that a longer one shows; the
// caller checks the hash. The server decides who may have it (DEP-041), so
// the request carries the token and organisation of every other call, to the
// server's own origin only: no redirect is followed.
func (cl *clients) object(ctx context.Context, kind, sha string, limit int64) ([]byte, error) {
	client := *cl.http
	client.CheckRedirect = func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }
	for waits := 0; ; waits++ {
		data, retry, err := cl.requestObject(ctx, &client, kind, sha, limit)
		if err == nil || retry == 0 || retry > maxObjectWait || waits == maxObjectWaits {
			return data, err
		}
		if cl.notices != nil {
			_, _ = fmt.Fprintf(cl.notices, "%s: the server's request limit is reached; going on in %s\n", name, retry)
		}
		wait := cl.wait
		if wait == nil {
			wait = sleep
		}
		if err := wait(ctx, retry); err != nil {
			return nil, fmt.Errorf("download %s: %w", sha, err)
		}
	}
}

// requestObject makes one request of object. A positive retry is how long
// the server asks to wait before another.
func (cl *clients) requestObject(ctx context.Context, client *http.Client, kind, sha string, limit int64) (data []byte, retry time.Duration, err error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, cl.server+"/v1/objects/"+kind+"/"+sha[:2]+"/"+sha, nil)
	if err != nil {
		return nil, 0, fmt.Errorf("download: %w", err)
	}
	headers{token: cl.token, org: cl.org}.set(req.Header)
	res, err := client.Do(req)
	if err != nil {
		return nil, 0, fmt.Errorf("download %s: %w", sha, err)
	}
	defer func() { _ = res.Body.Close() }()
	switch {
	case res.StatusCode == http.StatusOK:
		data, err := io.ReadAll(io.LimitReader(res.Body, limit+1))
		if err != nil {
			return nil, 0, fmt.Errorf("download %s: %w", sha, err)
		}
		return data, 0, nil
	case res.StatusCode == http.StatusNotFound:
		// The server answers both the same, so that nobody learns what exists.
		hint := ""
		if cl.token == "" {
			hint = ": run plux login or set " + tokenEnv
		}
		return nil, 0, fmt.Errorf("download %s: not found, or you may not read it%s", sha, hint)
	case res.StatusCode == http.StatusUnauthorized:
		return nil, 0, authError("download " + sha + ": " + cl.server + " refused the credential: run plux login or set " + tokenEnv)
	case res.StatusCode == http.StatusTooManyRequests:
		return nil, retryAfter(res.Header), fmt.Errorf("download %s: the server's request limit is reached (status %d); try again later", sha, res.StatusCode)
	case res.StatusCode >= 300 && res.StatusCode < 400:
		return nil, 0, fmt.Errorf("download %s: the server answered with a redirect%s, which is not followed: it would take your credential along", sha, redirectTarget(res))
	default:
		return nil, 0, fmt.Errorf("download %s: status %d", sha, res.StatusCode)
	}
}

// retryAfter is the wait a 429 asks for, at least a second.
func retryAfter(h http.Header) time.Duration {
	seconds, err := strconv.ParseInt(h.Get("Retry-After"), 10, 32)
	if err != nil {
		return objectWait
	}
	return max(time.Duration(seconds)*time.Second, time.Second)
}

// redirectTarget names the origin a redirect points at, never its path or
// query, which may carry a signature.
func redirectTarget(res *http.Response) string {
	to, err := res.Location()
	if err != nil {
		return ""
	}
	return " to " + (&url.URL{Scheme: to.Scheme, Host: to.Host}).String()
}

// sleep waits for d or the end of ctx.
func sleep(ctx context.Context, d time.Duration) error {
	timer := time.NewTimer(d)
	defer timer.Stop()
	select {
	case <-ctx.Done():
		return ctx.Err() //nolint:wrapcheck // the caller names the download
	case <-timer.C:
		return nil
	}
}
