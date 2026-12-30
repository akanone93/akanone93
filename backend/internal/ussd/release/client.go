// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"strings"
	"sync"
	"time"

	"connectrpc.com/connect"
	"google.golang.org/genproto/googleapis/rpc/errdetails"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

const (
	// callTimeout bounds a call that carries no bundle. A person waits for the
	// answer, and there is a last verified state to fall back on.
	callTimeout = 10 * time.Second
	// retryAfter is how long a failed call is not repeated, so that an api role
	// that is away does not slow down every session.
	retryAfter = 5 * time.Second
)

// ErrRefused is what a call that the api role refused with PLX-6309 matches
// with errors.Is: the runtime is unknown, revoked or not enrolled for what it
// asked for.
var ErrRefused = plxerr.Sentinel(plxerr.ServerRuntimeRefused)

// Prover makes the proof of a call with the runtime's proof key.
type Prover interface {
	// Proof returns a proof for one call of an RPC, named by its full
	// procedure. Each call needs a new one.
	Proof(ctx context.Context, procedure string) (string, error)
}

// ClientOptions says how the api role is reached. All of it but Limits and
// Now is required.
type ClientOptions struct {
	// HTTP is the mutual-TLS client (httpx.NewInternalClient).
	HTTP *http.Client
	// BaseURL is the address of the api role's internal listener.
	BaseURL   string
	RuntimeID string
	Prover    Prover
	// Limits are those of the installation. They bound what is read of an
	// answer, and an app can only have lower ones; the zero value is the
	// registry's defaults.
	Limits limits.Set
	// Now is the clock; nil is time.Now.
	Now func() time.Time
}

// Client calls the sync service of the api role. It also knows whether the
// api role still accepts the runtime: Releases and ChannelKeys that share a
// client forget what they hold together. It is safe for concurrent use.
type Client struct {
	rpc       runtimepbconnect.RuntimeSyncServiceClient
	runtimeID string
	prover    Prover
	now       func() time.Time
	limits    limits.Set
	places    places

	mu sync.Mutex
	// refused says that the last call that counts was refused with PLX-6309,
	// and until is when the next one is worth its time.
	refused bool
	until   time.Time
	// accepted says that the last call that counts was answered.
	accepted bool
	// epoch counts the refusals. What was asked for in an earlier epoch is
	// not kept.
	epoch uint64
	hooks []func()
}

// NewClient returns a client. It makes no call.
func NewClient(o ClientOptions) (*Client, error) {
	if o.HTTP == nil || o.BaseURL == "" || o.RuntimeID == "" || o.Prover == nil {
		return nil, errors.New("release: the HTTP client, the api role's address, the runtime's identifier and the prover are required")
	}
	if o.Limits.IsZero() {
		o.Limits = limits.Defaults()
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	return &Client{
		rpc: runtimepbconnect.NewRuntimeSyncServiceClient(o.HTTP, o.BaseURL,
			connect.WithReadMaxBytes(int(o.Limits.Get(limits.APIRequestSize)))),
		runtimeID: o.RuntimeID, prover: o.Prover, now: o.Now, limits: o.Limits,
	}, nil
}

// Accepted reports whether the api role answered the last call that says
// anything about it: the runtime is enrolled. An api role that is away does not
// change it (USSD-031).
func (c *Client) Accepted() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.accepted
}

// Check asks the api role whether it accepts the runtime. It returns an error
// that matches ErrRefused when it does not.
func (c *Client) Check(ctx context.Context) error {
	ctx, cancel := context.WithTimeout(ctx, callTimeout)
	defer cancel()
	return c.list(ctx)
}

// onRefusal has f called after each refusal of the runtime. The registered
// functions must not call the client.
func (c *Client) onRefusal(f func()) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.hooks = append(c.hooks, f)
}

// current returns the epoch of a piece of work that begins now, or an error
// when a call would only be refused again.
func (c *Client) current() (uint64, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.refused && c.now().Before(c.until) {
		return 0, plxerr.Wrap(plxerr.TextSessionStateUnavailable, ErrRefused, "the api role refuses this server runtime")
	}
	return c.epoch, nil
}

// holds reports whether what was begun in an epoch may still be kept.
func (c *Client) holds(epoch uint64) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.epoch == epoch
}

// settle notes the result of a call that began in an epoch. A result from
// before a refusal says nothing about the time after it.
func (c *Client) settle(epoch uint64, procedure string, err error) error {
	refused := isRefusal(err)
	c.mu.Lock()
	var hooks []func()
	if epoch == c.epoch && (err == nil || refused) {
		if refused && !c.refused {
			c.epoch++
			hooks = c.hooks
		}
		c.refused, c.accepted = refused, !refused
		c.until = c.now().Add(retryAfter)
	}
	c.mu.Unlock()
	if len(hooks) > 0 {
		c.places.clear()
	}
	for _, f := range hooks {
		f()
	}
	switch {
	case refused:
		return plxerr.New(plxerr.ServerRuntimeRefused, "the api role refused the call %s", procedure)
	case err != nil:
		return fmt.Errorf("release: %s: %w", procedure, err)
	}
	return nil
}

// isRefusal reports whether an answer is PLX-6309. The code is in a detail of
// the error and, as every Plux role writes it, at the start of its message.
func isRefusal(err error) bool {
	var ce *connect.Error
	if !errors.As(err, &ce) {
		return false
	}
	want := plxerr.ServerRuntimeRefused.String()
	for _, d := range ce.Details() {
		value, derr := d.Value()
		if info, ok := value.(*errdetails.ErrorInfo); derr == nil && ok && info.GetMetadata()["code"] == want {
			return true
		}
	}
	return strings.HasPrefix(ce.Message(), want)
}

// isMissing reports whether the api role answered that there is no such thing.
func isMissing(err error) bool { return connect.CodeOf(err) == connect.CodeNotFound }

// signed returns a request that says who calls, and the epoch it begins in.
func signed[Q any](ctx context.Context, c *Client, procedure string, msg *Q) (*connect.Request[Q], uint64, error) {
	c.mu.Lock()
	epoch := c.epoch
	c.mu.Unlock()
	proof, err := c.prover.Proof(ctx, procedure)
	if err != nil {
		return nil, 0, fmt.Errorf("release: prove the call %s: %w", procedure, err)
	}
	req := connect.NewRequest(msg)
	req.Header().Set(runtimeproof.HeaderRuntimeID, c.runtimeID)
	req.Header().Set(runtimeproof.Header, proof)
	return req, epoch, nil
}

// call makes a call with one answer.
func call[Q, S any](ctx context.Context, c *Client, procedure string, msg *Q,
	rpc func(context.Context, *connect.Request[Q]) (*connect.Response[S], error),
) (*S, error) {
	ctx, cancel := context.WithTimeout(ctx, callTimeout)
	defer cancel()
	req, epoch, err := signed(ctx, c, procedure, msg)
	if err != nil {
		return nil, err
	}
	res, err := rpc(ctx, req)
	if err := c.settle(epoch, procedure, err); err != nil {
		return nil, err
	}
	return res.Msg, nil
}

func (c *Client) manifest(ctx context.Context, msg *runtimepb.GetManifestRequest) (*runtimepb.GetManifestResponse, error) {
	return call(ctx, c, runtimepbconnect.RuntimeSyncServiceGetManifestProcedure, msg, c.rpc.GetManifest)
}

func (c *Client) control(ctx context.Context, msg *runtimepb.GetControlRequest) (*runtimepb.GetControlResponse, error) {
	return call(ctx, c, runtimepbconnect.RuntimeSyncServiceGetControlProcedure, msg, c.rpc.GetControl)
}

func (c *Client) metadata(ctx context.Context, msg *runtimepb.GetMetadataRequest) (*runtimepb.GetMetadataResponse, error) {
	return call(ctx, c, runtimepbconnect.RuntimeSyncServiceGetMetadataProcedure, msg, c.rpc.GetMetadata)
}

func (c *Client) channelKeys(ctx context.Context, app string) (*runtimepb.GetChannelKeysResponse, error) {
	return call(ctx, c, runtimepbconnect.RuntimeSyncServiceGetChannelKeysProcedure, &runtimepb.GetChannelKeysRequest{AppId: app}, c.rpc.GetChannelKeys)
}

func (c *Client) connectionSecrets(ctx context.Context, kind runtimepb.ConnectionKind, id string) (*runtimepb.GetConnectionSecretsResponse, error) {
	return call(ctx, c, runtimepbconnect.RuntimeSyncServiceGetConnectionSecretsProcedure,
		&runtimepb.GetConnectionSecretsRequest{Kind: kind, ConnectionId: id}, c.rpc.GetConnectionSecrets)
}

// bundle reads a bundle of the size its manifest names. More bytes than that
// are never read: they cannot be the bundle.
func (c *Client) bundle(ctx context.Context, msg *runtimepb.GetBundleRequest, size int64) ([]byte, error) {
	const procedure = runtimepbconnect.RuntimeSyncServiceGetBundleProcedure
	req, epoch, err := signed(ctx, c, procedure, msg)
	if err != nil {
		return nil, err
	}
	stream, err := c.rpc.GetBundle(ctx, req)
	if err != nil {
		return nil, c.settle(epoch, procedure, err)
	}
	defer func() { _ = stream.Close() }()
	var data []byte
	for stream.Receive() {
		data = append(data, stream.Msg().GetChunk()...)
		if int64(len(data)) > size {
			return nil, unverified("a bundle has more bytes than its manifest names")
		}
	}
	if err := c.settle(epoch, procedure, stream.Err()); err != nil {
		return nil, err
	}
	return data, nil
}
