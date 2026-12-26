// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"encoding/json"
	"fmt"
	"math"
	"net/http"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
	"github.com/nightCode42/plux3/backend/internal/ai/usage"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// AI serves AiService: requests to a model and the proposals they lead to
// (AI-005, ADR-0135).
type AI struct{ h *Handlers }

var _ pluxv1connect.AiServiceHandler = AI{}

// AI returns the AiService handler.
func (h *Handlers) AI() AI { return AI{h: h} }

// aiTasks maps the wire enumeration to the tasks. Unspecified is none here;
// only the choice of a model gives it a meaning.
var aiTasks = map[pluxv1.AiTask]prompts.Task{
	pluxv1.AiTask_AI_TASK_PAGE:   prompts.Page,
	pluxv1.AiTask_AI_TASK_EDIT:   prompts.Edit,
	pluxv1.AiTask_AI_TASK_GRAPH:  prompts.Graph,
	pluxv1.AiTask_AI_TASK_MOCK:   prompts.Mock,
	pluxv1.AiTask_AI_TASK_PLUGIN: prompts.Plugin,
}

// aiStatuses maps the states of a request to the wire enumeration.
var aiStatuses = map[proposal.Status]pluxv1.AiProposalStatus{
	proposal.Queued:    pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_QUEUED,
	proposal.Running:   pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_RUNNING,
	proposal.Ready:     pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_READY,
	proposal.Failed:    pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_FAILED,
	proposal.Cancelled: pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_CANCELLED,
	proposal.Applied:   pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_APPLIED,
	proposal.Rejected:  pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_REJECTED,
	proposal.Replaced:  pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_REPLACED,
	proposal.Expired:   pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_EXPIRED,
}

// aiStages maps the stages of a running request to the wire enumeration.
var aiStages = map[loop.Stage]pluxv1.AiStage{
	loop.StageThinking:  pluxv1.AiStage_AI_STAGE_THINKING,
	loop.StageReading:   pluxv1.AiStage_AI_STAGE_READING,
	loop.StageWriting:   pluxv1.AiStage_AI_STAGE_WRITING,
	loop.StageChecking:  pluxv1.AiStage_AI_STAGE_CHECKING,
	loop.StageRepairing: pluxv1.AiStage_AI_STAGE_REPAIRING,
}

// aiTaskOf reads a task from the wire. A task this server does not know is
// refused, not taken for another one.
func aiTaskOf(t pluxv1.AiTask) (prompts.Task, error) {
	task, ok := aiTasks[t]
	if !ok {
		return "", plxerr.New(plxerr.InvalidEnumValue, "there is no AI task %s", t)
	}
	return task, nil
}

// aiTaskProto is the inverse of aiTaskOf; every task becomes unspecified.
func aiTaskProto(task prompts.Task) pluxv1.AiTask {
	for wire, t := range aiTasks {
		if t == task {
			return wire
		}
	}
	return pluxv1.AiTask_AI_TASK_UNSPECIFIED
}

// count converts a number of things for the wire.
func count(n int) int32 { return int32(max(0, min(n, math.MaxInt32))) } //nolint:gosec // clamped

// GetAiAvailability says which tasks the caller can use on an app.
func (s AI) GetAiAvailability(ctx context.Context, req *connect.Request[pluxv1.GetAiAvailabilityRequest]) (*connect.Response[pluxv1.GetAiAvailabilityResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetAiAvailabilityResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		tasks, levels, err := s.h.Proposals.Available(ctx, p, req.Msg.GetAppId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.GetAiAvailabilityResponse{Limits: limitProtos(levels)}
		for _, a := range tasks {
			t := &pluxv1.AiTaskAvailability{Task: aiTaskProto(a.Task), Available: a.Refusal == nil}
			if a.Refusal != nil {
				t.Code, t.Reason = a.Refusal.Code.String(), a.Refusal.Message
			} else {
				t.Provider, t.Model = a.Target.Provider, a.Target.Name
				t.Local, t.Images = a.Target.Local, a.Target.Profile.Images
			}
			out.Tasks = append(out.Tasks, t)
		}
		return out, nil
	})
}

// StartProposal queues a request.
func (s AI) StartProposal(ctx context.Context, req *connect.Request[pluxv1.StartProposalRequest]) (*connect.Response[pluxv1.StartProposalResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.StartProposalResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		m := req.Msg
		task, err := aiTaskOf(m.GetTask())
		if err != nil {
			return nil, err
		}
		got, err := s.h.Proposals.Start(ctx, p, proposal.Ask{
			AppID: m.GetAppId(), PluginID: m.GetPluginId(), Task: task, Prompt: m.GetPrompt(), Document: m.GetDocument(), Nodes: m.GetNodeIds(),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out, err := proposalProto(p, got)
		return &pluxv1.StartProposalResponse{Proposal: out}, err
	})
}

// WatchProposal streams how far a request is.
func (s AI) WatchProposal(ctx context.Context, req *connect.Request[pluxv1.WatchProposalRequest], stream *connect.ServerStream[pluxv1.WatchProposalResponse]) error {
	p, err := s.h.principal(ctx, req.Header(), "")
	if err != nil {
		return err
	}
	refresh := s.h.refresher(pluxv1connect.AiServiceWatchProposalProcedure, req.Header())
	return s.h.Proposals.Watch(ctx, p, req.Msg.GetId(), refresh, func(u proposal.Update) error { //nolint:wrapcheck // a domain error
		m, err := updateProto(p, u)
		if err != nil {
			return err
		}
		return stream.Send(m) //nolint:wrapcheck // the stream's own error
	})
}

// updateProto converts a message to a watcher for the wire.
func updateProto(p auth.Principal, u proposal.Update) (*pluxv1.WatchProposalResponse, error) {
	out := &pluxv1.WatchProposalResponse{Status: aiStatuses[u.Status]}
	if u.Step != nil {
		out.Stage, out.Items = aiStages[u.Step.Stage], u.Step.Items
		out.Attempt, out.Findings, out.Applied = count(u.Step.Attempt), count(u.Step.Findings), count(u.Step.Applied)
		out.Documents = aiDocumentProtos(u.Step.Documents)
	}
	if u.Proposal == nil {
		return out, nil
	}
	var err error
	out.Proposal, err = proposalProto(p, *u.Proposal)
	return out, err
}

// CancelProposal stops a request that has not finished.
func (s AI) CancelProposal(ctx context.Context, req *connect.Request[pluxv1.CancelProposalRequest]) (*connect.Response[pluxv1.CancelProposalResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.CancelProposalResponse, error) {
		out, err := s.one(ctx, req.Header(), func(ctx context.Context, p auth.Principal) (proposal.Proposal, error) {
			return s.h.Proposals.Cancel(ctx, p, req.Msg.GetId()) //nolint:wrapcheck // a domain error
		})
		return &pluxv1.CancelProposalResponse{Proposal: out}, err
	})
}

// RefineProposal asks for a change of a proposal.
func (s AI) RefineProposal(ctx context.Context, req *connect.Request[pluxv1.RefineProposalRequest]) (*connect.Response[pluxv1.RefineProposalResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RefineProposalResponse, error) {
		out, err := s.one(ctx, req.Header(), func(ctx context.Context, p auth.Principal) (proposal.Proposal, error) {
			return s.h.Proposals.Refine(ctx, p, req.Msg.GetId(), req.Msg.GetPrompt()) //nolint:wrapcheck // a domain error
		})
		return &pluxv1.RefineProposalResponse{Proposal: out}, err
	})
}

// GetProposal returns a proposal with its changes.
func (s AI) GetProposal(ctx context.Context, req *connect.Request[pluxv1.GetProposalRequest]) (*connect.Response[pluxv1.GetProposalResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetProposalResponse, error) {
		out, err := s.one(ctx, req.Header(), func(ctx context.Context, p auth.Principal) (proposal.Proposal, error) {
			return s.h.Proposals.Get(ctx, p, req.Msg.GetId()) //nolint:wrapcheck // a domain error
		})
		return &pluxv1.GetProposalResponse{Proposal: out}, err
	})
}

// RejectProposal closes a proposal without writing anything.
func (s AI) RejectProposal(ctx context.Context, req *connect.Request[pluxv1.RejectProposalRequest]) (*connect.Response[pluxv1.RejectProposalResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RejectProposalResponse, error) {
		out, err := s.one(ctx, req.Header(), func(ctx context.Context, p auth.Principal) (proposal.Proposal, error) {
			return s.h.Proposals.Reject(ctx, p, req.Msg.GetId()) //nolint:wrapcheck // a domain error
		})
		return &pluxv1.RejectProposalResponse{Proposal: out}, err
	})
}

// one resolves the caller and converts the one proposal that f returns.
func (s AI) one(ctx context.Context, header http.Header, f func(context.Context, auth.Principal) (proposal.Proposal, error)) (*pluxv1.AiProposal, error) {
	p, err := s.h.principal(ctx, header, "")
	if err != nil {
		return nil, err
	}
	got, err := f(ctx, p)
	if err != nil {
		return nil, err
	}
	return proposalProto(p, got)
}

// ListProposals lists the caller's proposals of an app.
func (s AI) ListProposals(ctx context.Context, req *connect.Request[pluxv1.ListProposalsRequest]) (*connect.Response[pluxv1.ListProposalsResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListProposalsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		page := req.Msg.GetPage()
		q := Query{OrderBy: "created_at desc", Filters: map[string]func(Item) string{
			"plugin_id": func(m Item) string { return m.(*pluxv1.AiProposal).GetPluginId() },
			"status":    func(m Item) string { return m.(*pluxv1.AiProposal).GetStatus().String() },
		}}
		clauses, err := q.Parse(page)
		if err != nil {
			return nil, err
		}
		scope := req.Msg.GetAppId() + "/" + p.UserID
		before, size, err := s.h.Pages.Request(req.Spec().Procedure, scope, page)
		if err != nil {
			return nil, err
		}
		list, err := s.h.Proposals.List(ctx, p, req.Msg.GetAppId(), before, size)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListProposalsResponse{Page: &pluxv1.PageResult{}}
		var last storage.Cursor
		for _, one := range list {
			last = storage.Cursor{Time: one.CreatedAt, ID: one.ID}
			item, err := proposalProto(p, one)
			if err != nil {
				return nil, err
			}
			if q.Keep(clauses, item) {
				out.Proposals = append(out.Proposals, item)
			}
		}
		out.Page.NextPageToken = s.h.Pages.Next(req.Spec().Procedure, scope, page, len(list), size, last)
		return out, Mask(page.GetReadMask(), out.Proposals)
	})
}

// PreviewProposal returns the documents as they would be with some changes.
func (s AI) PreviewProposal(ctx context.Context, req *connect.Request[pluxv1.PreviewProposalRequest]) (*connect.Response[pluxv1.PreviewProposalResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.PreviewProposalResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		got, err := s.h.Proposals.Preview(ctx, p, req.Msg.GetId(), req.Msg.GetChanges())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.PreviewProposalResponse{
			Before: aiDocumentProtos(got.Before), After: aiDocumentProtos(got.After), Conflicts: conflictProtos(got.Conflicts),
		}, nil
	})
}

// ApplyProposal writes the accepted changes to the drafts.
func (s AI) ApplyProposal(ctx context.Context, req *connect.Request[pluxv1.ApplyProposalRequest]) (*connect.Response[pluxv1.ApplyProposalResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.ApplyProposalResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		m := req.Msg
		w, err := s.h.Proposals.Apply(ctx, p, m.GetId(), proposal.Decision{
			Changes: m.GetChanges(), Session: m.GetSessionId(), AppSession: m.GetAppSessionId(), EditorSession: m.GetEditorSessionId(), Step: m.GetStepId(),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ApplyProposalResponse{Conflicts: conflictProtos(w.Conflicts)}
		for _, d := range w.Drafts {
			out.Drafts = append(out.Drafts, draftResultProto(d))
		}
		out.Proposal, err = proposalProto(p, w.Proposal)
		return out, err
	})
}

// GetAiUsage reports what was used.
func (s AI) GetAiUsage(ctx context.Context, req *connect.Request[pluxv1.GetAiUsageRequest]) (*connect.Response[pluxv1.GetAiUsageResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetAiUsageResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		from, err := dayOf("from", req.Msg.GetFrom())
		if err != nil {
			return nil, err
		}
		to, err := dayOf("to", req.Msg.GetTo())
		if err != nil {
			return nil, err
		}
		r, err := s.h.Proposals.Usage(ctx, p, from, to)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.GetAiUsageResponse{Total: aiUsageProto(r.Total), Limits: limitProtos(r.Limits)}
		for _, row := range r.Rows {
			out.Rows = append(out.Rows, &pluxv1.AiUsageRow{
				Actor: &pluxv1.Actor{Kind: auth.KindUser, Id: row.UserID, Display: row.UserName},
				Task:  aiTaskProto(row.Task), Provider: row.Provider, Model: row.Model, Usage: aiUsageProto(row),
			})
		}
		return out, nil
	})
}

// dayOf reads a day from the wire; an empty one is the zero time.
func dayOf(name, s string) (time.Time, error) {
	if s == "" {
		return time.Time{}, nil
	}
	day, err := time.Parse(time.DateOnly, s)
	if err != nil {
		return time.Time{}, plxerr.New(plxerr.InvalidFormat, "%s is a day written as 2026-01-31", name)
	}
	return day, nil
}

// aiUsageProto converts a use for the wire.
func aiUsageProto(u usage.Use) *pluxv1.AiUsage {
	return &pluxv1.AiUsage{
		Requests: u.Requests, Calls: u.Calls, InputTokens: int64(u.Tokens.InputTokens),
		OutputTokens: int64(u.Tokens.OutputTokens), CachedTokens: int64(u.Tokens.CachedTokens),
	}
}

// proposalProto converts a proposal of the caller for the wire. People see
// their own proposals only, so the caller is the author.
func proposalProto(p auth.Principal, one proposal.Proposal) (*pluxv1.AiProposal, error) {
	out := &pluxv1.AiProposal{
		Id: one.ID, AppId: one.AppID, PluginId: one.PluginID, Task: aiTaskProto(one.Task), Prompt: one.Prompt,
		Document: one.Document, NodeIds: one.Nodes, Follows: one.Follows, Status: aiStatuses[one.Status], Actor: actorProto(p.Actor()),
		Provider: one.Provider, Model: one.Model, Local: one.Local, PromptVersion: one.PromptVersion,
		Usage:          aiUsageProto(usage.Use{Requests: 1, Calls: int64(one.Calls), Tokens: one.Usage}),
		UsageEstimated: one.Usage.Estimated, Summary: one.Summary, Warnings: diagnosticProtos(one.Warnings),
		ErrorCode: one.ErrorCode, ErrorMessage: one.ErrorMessage, Errors: diagnosticProtos(one.Errors),
		CreatedAt: ts(one.CreatedAt), FinishedAt: ts(one.FinishedAt), DecidedAt: ts(one.DecidedAt), ExpiresAt: ts(one.ExpiresAt),
	}
	accepted := make(map[int32]bool, len(one.Accepted))
	for _, id := range one.Accepted {
		accepted[id] = true
	}
	for _, c := range one.Changes {
		change, err := changeProto(c)
		if err != nil {
			return nil, err
		}
		change.Accepted = accepted[change.GetId()]
		out.Changes = append(out.Changes, change)
	}
	return out, nil
}

// changeProto converts a change for the wire.
func changeProto(c ops.Change) (*pluxv1.AiChange, error) {
	before, err := jsonBytes(c.Before)
	if err != nil {
		return nil, err
	}
	after, err := jsonBytes(c.After)
	if err != nil {
		return nil, err
	}
	return &pluxv1.AiChange{
		Id: count(c.ID), Group: count(c.Group), Op: c.Op, File: c.File, Target: c.Target, Node: c.Node, Slot: c.Slot,
		Index: int32(max(-1, min(c.Index, math.MaxInt32))), Path: c.Path, Name: c.Name, //nolint:gosec // clamped
		Before: before, After: after, Security: c.Security,
	}, nil
}

// jsonBytes encodes a JSON value; nothing for none.
func jsonBytes(v any) ([]byte, error) {
	if v == nil {
		return nil, nil
	}
	data, err := json.Marshal(v)
	if err != nil {
		return nil, fmt.Errorf("api: encode a value: %w", err)
	}
	return data, nil
}

func aiDocumentProtos(docs []proposal.Document) []*pluxv1.AiDocument {
	out := make([]*pluxv1.AiDocument, len(docs))
	for i, d := range docs {
		out[i] = &pluxv1.AiDocument{Path: d.Path, Content: d.Content}
	}
	return out
}

func conflictProtos(conflicts []ops.Conflict) []*pluxv1.AiConflict {
	out := make([]*pluxv1.AiConflict, len(conflicts))
	for i, c := range conflicts {
		out[i] = &pluxv1.AiConflict{Change: count(c.Change), Reason: c.Reason}
	}
	return out
}
