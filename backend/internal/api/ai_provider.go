// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"net/http"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

// AIProviders serves AiProviderService: the providers, the models and what an
// organisation allows (AI-001, AI-040).
type AIProviders struct{ h *Handlers }

var _ pluxv1connect.AiProviderServiceHandler = AIProviders{}

// AIProviders returns the AiProviderService handler.
func (h *Handlers) AIProviders() AIProviders { return AIProviders{h: h} }

// aiPolicies maps the wire enumeration to the policies.
var aiPolicies = map[pluxv1.AiProviders]setup.Policy{
	pluxv1.AiProviders_AI_PROVIDERS_OFF:   setup.PolicyOff,
	pluxv1.AiProviders_AI_PROVIDERS_LOCAL: setup.PolicyLocal,
	pluxv1.AiProviders_AI_PROVIDERS_ANY:   setup.PolicyAny,
}

// aiTests maps the states of a model's test to the wire enumeration.
var aiTests = map[setup.TestStatus]pluxv1.AiModelTest{
	setup.Untested: pluxv1.AiModelTest_AI_MODEL_TEST_UNTESTED,
	setup.Testing:  pluxv1.AiModelTest_AI_MODEL_TEST_TESTING,
	setup.Passed:   pluxv1.AiModelTest_AI_MODEL_TEST_PASSED,
	setup.Failed:   pluxv1.AiModelTest_AI_MODEL_TEST_FAILED,
}

// scope returns the authority a call acts under: the installation's when it
// asks for it, and otherwise the organisation's.
func (s AIProviders) scope(ctx context.Context, header http.Header, installation bool) (setup.Scope, error) {
	if installation {
		id, err := identity(ctx)
		if err != nil {
			return setup.Scope{}, err
		}
		return setup.Installation(id) //nolint:wrapcheck // a domain error
	}
	p, err := s.h.principal(ctx, header, "")
	if err != nil {
		return setup.Scope{}, err
	}
	return setup.Organization(p) //nolint:wrapcheck // a domain error
}

// ListAiProviders lists the providers with their models.
func (s AIProviders) ListAiProviders(ctx context.Context, req *connect.Request[pluxv1.ListAiProvidersRequest]) (*connect.Response[pluxv1.ListAiProvidersResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListAiProvidersResponse, error) {
		sc, err := s.scope(ctx, req.Header(), req.Msg.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		providers, choices, err := s.h.AISetup.List(ctx, sc)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListAiProvidersResponse{Tasks: choiceProtos(choices)}
		for _, one := range providers {
			out.Providers = append(out.Providers, aiProviderProto(one))
		}
		return out, nil
	})
}

// CreateAiProvider adds a provider.
func (s AIProviders) CreateAiProvider(ctx context.Context, req *connect.Request[pluxv1.CreateAiProviderRequest]) (*connect.Response[pluxv1.CreateAiProviderResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.CreateAiProviderResponse, error) {
		sc, err := s.scope(ctx, req.Header(), req.Msg.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		got, err := s.h.AISetup.CreateProvider(ctx, sc, req.Msg.GetKey(), aiProviderSpecOf(req.Msg.GetSpec()))
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.CreateAiProviderResponse{Provider: aiProviderProto(got)}, nil
	})
}

// UpdateAiProvider changes a provider.
func (s AIProviders) UpdateAiProvider(ctx context.Context, req *connect.Request[pluxv1.UpdateAiProviderRequest]) (*connect.Response[pluxv1.UpdateAiProviderResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.UpdateAiProviderResponse, error) {
		sc, err := s.scope(ctx, req.Header(), req.Msg.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		got, err := s.h.AISetup.UpdateProvider(ctx, sc, req.Msg.GetId(), aiProviderSpecOf(req.Msg.GetSpec()))
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.UpdateAiProviderResponse{Provider: aiProviderProto(got)}, nil
	})
}

// DeleteAiProvider removes a provider with its models.
func (s AIProviders) DeleteAiProvider(ctx context.Context, req *connect.Request[pluxv1.DeleteAiProviderRequest]) (*connect.Response[pluxv1.DeleteAiProviderResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.DeleteAiProviderResponse, error) {
		sc, err := s.scope(ctx, req.Header(), req.Msg.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		return &pluxv1.DeleteAiProviderResponse{}, s.h.AISetup.DeleteProvider(ctx, sc, req.Msg.GetId()) //nolint:wrapcheck // a domain error
	})
}

// CreateAiModel adds a model of a provider.
func (s AIProviders) CreateAiModel(ctx context.Context, req *connect.Request[pluxv1.CreateAiModelRequest]) (*connect.Response[pluxv1.CreateAiModelResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.CreateAiModelResponse, error) {
		m := req.Msg
		sc, err := s.scope(ctx, req.Header(), m.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		got, err := s.h.AISetup.CreateModel(ctx, sc, m.GetProviderId(), m.GetModel(), m.GetName(), int(m.GetContextTokens()))
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.CreateAiModelResponse{Model: aiModelProto(got)}, nil
	})
}

// UpdateAiModel changes a model's name and the size of its context window.
func (s AIProviders) UpdateAiModel(ctx context.Context, req *connect.Request[pluxv1.UpdateAiModelRequest]) (*connect.Response[pluxv1.UpdateAiModelResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.UpdateAiModelResponse, error) {
		m := req.Msg
		sc, err := s.scope(ctx, req.Header(), m.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		got, err := s.h.AISetup.UpdateModel(ctx, sc, m.GetId(), m.GetName(), int(m.GetContextTokens()))
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.UpdateAiModelResponse{Model: aiModelProto(got)}, nil
	})
}

// DeleteAiModel removes a model.
func (s AIProviders) DeleteAiModel(ctx context.Context, req *connect.Request[pluxv1.DeleteAiModelRequest]) (*connect.Response[pluxv1.DeleteAiModelResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.DeleteAiModelResponse, error) {
		sc, err := s.scope(ctx, req.Header(), req.Msg.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		return &pluxv1.DeleteAiModelResponse{}, s.h.AISetup.DeleteModel(ctx, sc, req.Msg.GetId()) //nolint:wrapcheck // a domain error
	})
}

// TestAiModel has a model tested again.
func (s AIProviders) TestAiModel(ctx context.Context, req *connect.Request[pluxv1.TestAiModelRequest]) (*connect.Response[pluxv1.TestAiModelResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.TestAiModelResponse, error) {
		sc, err := s.scope(ctx, req.Header(), req.Msg.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		got, err := s.h.AISetup.TestModel(ctx, sc, req.Msg.GetId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.TestAiModelResponse{Model: aiModelProto(got)}, nil
	})
}

// SetAiTaskModel says which model does a task.
func (s AIProviders) SetAiTaskModel(ctx context.Context, req *connect.Request[pluxv1.SetAiTaskModelRequest]) (*connect.Response[pluxv1.SetAiTaskModelResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.SetAiTaskModelResponse, error) {
		m := req.Msg
		sc, err := s.scope(ctx, req.Header(), m.GetInstallationWide())
		if err != nil {
			return nil, err
		}
		task := setup.AnyTask
		if m.GetTask() != pluxv1.AiTask_AI_TASK_UNSPECIFIED {
			if task, err = aiTaskOf(m.GetTask()); err != nil {
				return nil, err
			}
		}
		choices, err := s.h.AISetup.SetChoice(ctx, sc, task, m.GetModelId(), m.GetFallbackModelId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SetAiTaskModelResponse{Tasks: choiceProtos(choices)}, nil
	})
}

// GetAiPolicy returns what the organisation allows, to everybody in it.
func (s AIProviders) GetAiPolicy(ctx context.Context, req *connect.Request[pluxv1.GetAiPolicyRequest]) (*connect.Response[pluxv1.GetAiPolicyResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetAiPolicyResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		policy, enabled, err := s.h.AISetup.GetPolicy(ctx, p.OrganizationID)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.GetAiPolicyResponse{Providers: aiPolicyProto(policy), Enabled: enabled}, nil
	})
}

// SetAiPolicy changes what the organisation allows.
func (s AIProviders) SetAiPolicy(ctx context.Context, req *connect.Request[pluxv1.SetAiPolicyRequest]) (*connect.Response[pluxv1.SetAiPolicyResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.SetAiPolicyResponse, error) {
		sc, err := s.scope(ctx, req.Header(), false)
		if err != nil {
			return nil, err
		}
		if err := s.h.AISetup.SetPolicy(ctx, sc, aiPolicies[req.Msg.GetProviders()]); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SetAiPolicyResponse{Providers: req.Msg.GetProviders()}, nil
	})
}

// aiPolicyProto is the inverse of aiPolicies.
func aiPolicyProto(policy setup.Policy) pluxv1.AiProviders {
	for wire, p := range aiPolicies {
		if p == policy {
			return wire
		}
	}
	return pluxv1.AiProviders_AI_PROVIDERS_UNSPECIFIED
}

// aiProviderSpecOf reads what an administrator says about a provider.
func aiProviderSpecOf(m *pluxv1.AiProviderSpec) setup.ProviderSpec {
	return setup.ProviderSpec{
		Name: m.GetName(), BaseURL: m.GetBaseUrl(), Credential: m.GetCredential(), ClearCredential: m.GetClearCredential(),
		Enabled: m.GetEnabled(), OfferedToAll: m.GetOfferedToAll(), OfferedTo: m.GetOfferedTo(),
	}
}

func aiProviderProto(p setup.Provider) *pluxv1.AiProvider {
	out := &pluxv1.AiProvider{
		Id: p.ID, Key: p.Key, Name: p.Name, BaseUrl: p.BaseURL, CredentialHint: p.CredentialHint, Enabled: p.Enabled,
		Installation: p.Installation, Local: p.Local, OfferedToAll: p.OfferedToAll, OfferedTo: p.OfferedTo,
		CreatedAt: ts(p.CreatedAt), UpdatedAt: ts(p.UpdatedAt),
	}
	for _, m := range p.Models {
		out.Models = append(out.Models, aiModelProto(m))
	}
	return out
}

func aiModelProto(m setup.Model) *pluxv1.AiModel {
	return &pluxv1.AiModel{
		Id: m.ID, ProviderId: m.ProviderID, Model: m.Model, Name: m.Name, ContextTokens: count(m.ContextTokens),
		Test: aiTests[m.Test], TestCode: m.TestCode, TestMessage: m.TestMessage, TestedAt: ts(m.TestedAt),
		Format: string(m.Profile.Format), Images: m.Profile.Images, ReportsUsage: m.Profile.Reports,
	}
}

func choiceProtos(choices []setup.Choice) []*pluxv1.AiTaskModel {
	out := make([]*pluxv1.AiTaskModel, len(choices))
	for i, c := range choices {
		out[i] = &pluxv1.AiTaskModel{Task: aiTaskProto(c.Task), ModelId: c.ModelID, FallbackModelId: c.FallbackModelID, Installation: c.Installation}
	}
	return out
}
