// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package jobs runs the server's background work as durable rows in
// PostgreSQL (SRV-024, ADR-0007).
//
// A job is enqueued in the same transaction as the change that causes
// it, so state and work never disagree: a publish is either recorded and
// queued, or neither. Retries, backoff, uniqueness keys and job state
// are rows an operator can read with psql.
//
// Jobs run in the worker role, and those of the queue "ai" in the ai role.
// The api role builds a client that can enqueue but does not start, so a
// handler can queue work without ever executing it (ADR-0006).
package jobs

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
	"github.com/riverqueue/river"
	"github.com/riverqueue/river/riverdriver/riverpgxv5"
	"github.com/riverqueue/river/rivermigrate"
	"github.com/riverqueue/river/rivertype"
)

// JobTimeout is the longest one attempt of a job runs: the queue cancels
// it then. A job's own record still marked running long after it was last
// started belongs to an attempt that died with its process.
const JobTimeout = 30 * time.Minute

// Queue names the queues this phase uses. Each is a separate lane, so a
// long asset job never starves a publish.
const (
	// QueuePublish runs the publish pipeline (SRV-050).
	QueuePublish = "publish"
	// QueueDelta generates deltas (REL-022).
	QueueDelta = "delta"
	// QueueAsset processes uploaded assets (SRV-060).
	QueueAsset = "asset"
	// QueueMaintenance runs retention and other periodic work (REL-007).
	QueueMaintenance = "maintenance"
	// QueueFunction runs function builds on the builder role (FN-016).
	QueueFunction = "function"
	// QueueExport pushes publishes to Git remotes (GOV-011); a slow or
	// unreachable remote must not hold up a publish.
	QueueExport = "export"
	// QueueControl signs control documents and sends the silent pushes
	// that follow, apart from the publish lane so that a kill switch never
	// waits behind a long publish (SYN-060, NFR-024).
	QueueControl = "control"
	// QueueRender runs the visual-diff render jobs of release requests; a
	// long render must not hold up a publish (O-9).
	QueueRender = "render"
	// QueueAI asks models on behalf of people who are authoring (AI-001).
	// Only the ai role serves it: it alone has a way to a model.
	QueueAI = "ai"
)

// aiWorkers is how many AI requests one process of the ai role runs at once.
// They mostly wait for a model; the limits per organisation and person are
// the service's (AI-041).
const aiWorkers = 32

// queues are the queues a worker serves, with how many jobs each runs at
// once.
var queues = map[string]river.QueueConfig{
	QueuePublish:     {MaxWorkers: 4},
	QueueDelta:       {MaxWorkers: 8},
	QueueAsset:       {MaxWorkers: 4},
	QueueMaintenance: {MaxWorkers: 1},
	QueueFunction:    {MaxWorkers: 2},
	QueueExport:      {MaxWorkers: 2},
	QueueControl:     {MaxWorkers: 4},
	QueueRender:      {MaxWorkers: 2},
}

// Workers is the set of job types a worker process runs. It wraps
// River's own set so that the client can tell an empty set from a
// missing one: a worker process that registers no job type starts no
// queues rather than failing.
type Workers struct {
	river *river.Workers
	n     int
}

// NewWorkers returns an empty set.
func NewWorkers() *Workers { return &Workers{river: river.NewWorkers()} }

// AddWorker registers the worker of one job type.
func AddWorker[T river.JobArgs](w *Workers, worker river.Worker[T]) {
	river.AddWorker(w.river, worker)
	w.n++
}

// Len returns how many job types are registered.
func (w *Workers) Len() int {
	if w == nil {
		return 0
	}
	return w.n
}

// Client enqueues and, in the worker and ai roles, runs jobs.
type Client struct {
	river *river.Client[pgx.Tx]
	pool  *pgxpool.Pool
	// running is true when this client also works jobs.
	running bool
}

// Options configures New.
type Options struct {
	// Pool is the database.
	Pool *pgxpool.Pool
	// Workers are the job types to run. An api-role client registers
	// none and only enqueues.
	Workers *Workers
	// Run starts the queues; only the worker role sets it.
	Run bool
	// RunAI starts the queue of the ai role; only that role sets it. A
	// process that runs nothing else stays out of the leader election: the
	// leader schedules and rescues the jobs of every queue, which is the
	// worker role's duty.
	RunAI bool
	// Periodic are jobs the worker role enqueues on a schedule, such as the
	// maintenance sweep. River's leader election makes one worker enqueue each, however
	// many replicas run.
	Periodic []*river.PeriodicJob
	// Log receives job events.
	Log *slog.Logger
}

// New builds the client. It does not start it; call Start.
func New(opts Options) (*Client, error) {
	if opts.Pool == nil {
		return nil, errors.New("jobs: a database pool is required")
	}
	// Queues are configured only when there is something to run: River
	// refuses a client that serves queues with no registered job type,
	// and a worker process with none is a valid, idle process.
	run := (opts.Run || opts.RunAI) && opts.Workers.Len() > 0
	cfg := &river.Config{Logger: opts.Log}
	if run {
		cfg.Queues = map[string]river.QueueConfig{}
		if opts.Run {
			maps.Copy(cfg.Queues, queues)
			cfg.PeriodicJobs = opts.Periodic
		}
		if opts.RunAI {
			cfg.Queues[QueueAI] = river.QueueConfig{MaxWorkers: aiWorkers}
		}
		cfg.LeaderElectionDisabled = !opts.Run
		cfg.Workers = opts.Workers.river
		cfg.FetchCooldown = 100 * time.Millisecond
		cfg.JobTimeout = JobTimeout
	}
	c, err := river.NewClient(riverpgxv5.New(opts.Pool), cfg)
	if err != nil {
		return nil, fmt.Errorf("jobs: %w", err)
	}
	return &Client{river: c, pool: opts.Pool, running: run}, nil
}

// migrationLock is the class of the advisory lock River's schema is migrated
// under; the schema's name is the other half of the key. It never changes, so
// that every process of every version takes the same lock.
const migrationLock int32 = 0x52495652 // "RIVR"

// Migrate applies River's own schema. It runs with the server's migrations,
// under the same start-up path, and like them it is safe to call from every
// process at once: River takes no lock of its own, so this does (SRV-021).
func Migrate(ctx context.Context, pool *pgxpool.Pool) error {
	m, err := rivermigrate.New(riverpgxv5.New(pool), nil)
	if err != nil {
		return fmt.Errorf("jobs: %w", err)
	}
	// A connection beside the pool holds the lock: processes that wait take
	// none that the one that migrates needs. Closing it gives the lock up.
	conn, err := pgx.ConnectConfig(ctx, pool.Config().ConnConfig)
	if err != nil {
		return fmt.Errorf("jobs: connect to migrate: %w", err)
	}
	defer func() { _ = conn.Close(context.WithoutCancel(ctx)) }()
	if _, err := conn.Exec(ctx, `SELECT pg_advisory_lock($1::int, hashtext(current_schema()))`, migrationLock); err != nil {
		return fmt.Errorf("jobs: take the migration lock: %w", err)
	}
	if _, err := m.Migrate(ctx, rivermigrate.DirectionUp, nil); err != nil {
		return fmt.Errorf("jobs: migrate: %w", err)
	}
	return nil
}

// Start begins working jobs. On a client that only enqueues it does
// nothing, so a caller need not know the role.
func (c *Client) Start(ctx context.Context) error {
	if !c.running {
		return nil
	}
	if err := c.river.Start(ctx); err != nil {
		return fmt.Errorf("jobs: start: %w", err)
	}
	return nil
}

// Stop drains the queues, letting running jobs finish until the context
// is done (SRV-007).
func (c *Client) Stop(ctx context.Context) error {
	if !c.running {
		return nil
	}
	if err := c.river.Stop(ctx); err != nil {
		return fmt.Errorf("jobs: stop: %w", err)
	}
	return nil
}

// InsertTx enqueues a job inside an existing transaction, so the job and
// the change that causes it commit together (SRV-024).
func (c *Client) InsertTx(ctx context.Context, tx pgx.Tx, args river.JobArgs, opts *river.InsertOpts) (*rivertype.JobRow, error) {
	res, err := c.river.InsertTx(ctx, tx, args, opts)
	if err != nil {
		return nil, fmt.Errorf("jobs: enqueue %s: %w", args.Kind(), err)
	}
	return res.Job, nil
}

// QueueDepths returns how many jobs wait in each queue, for the
// plux_jobs_queue_depth metric of Appendix G.1.
func (c *Client) QueueDepths(ctx context.Context) (map[string]int, error) {
	rows, err := c.pool.Query(ctx,
		`SELECT queue, count(*) FROM river_job WHERE state IN ('available', 'retryable') GROUP BY queue`)
	if err != nil {
		return nil, fmt.Errorf("jobs: queue depths: %w", err)
	}
	defer rows.Close()
	out := map[string]int{}
	for rows.Next() {
		var queue string
		var n int
		if err := rows.Scan(&queue, &n); err != nil {
			return nil, fmt.Errorf("jobs: queue depths: %w", err)
		}
		out[queue] = n
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("jobs: queue depths: %w", err)
	}
	return out, nil
}

// StateCount is how many jobs of one queue are in one state: "waiting" to
// run, "retrying" after a failure, or "discarded" after the last attempt.
type StateCount struct {
	Queue string
	State string
	Count int
}

// StateCounts returns the jobs that wait, retry or were given up on, by queue
// and state, for the installation's jobs page (STU-116). QueueDepths stays
// the metric's count of everything still to run.
func (c *Client) StateCounts(ctx context.Context) ([]StateCount, error) {
	rows, err := c.pool.Query(ctx,
		`SELECT queue, CASE state WHEN 'available' THEN 'waiting' WHEN 'retryable' THEN 'retrying' ELSE 'discarded' END AS shown,
		        count(*)
		   FROM river_job WHERE state IN ('available', 'retryable', 'discarded')
		  GROUP BY queue, shown ORDER BY queue, shown`)
	if err != nil {
		return nil, fmt.Errorf("jobs: state counts: %w", err)
	}
	out, err := pgx.CollectRows(rows, pgx.RowToStructByPos[StateCount])
	if err != nil {
		return nil, fmt.Errorf("jobs: state counts: %w", err)
	}
	return out, nil
}

// Every returns a periodic job that enqueues args at an interval, and
// once when a worker starts.
func Every(interval time.Duration, args river.JobArgs) *river.PeriodicJob {
	return river.NewPeriodicJob(river.PeriodicInterval(interval),
		func() (river.JobArgs, *river.InsertOpts) { return args, nil },
		&river.PeriodicJobOpts{RunOnStart: true})
}

// Queues returns the queue names a worker serves, in a stable order.
func Queues() []string {
	return []string{QueueAsset, QueueDelta, QueueMaintenance, QueuePublish}
}
