// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"errors"
	"fmt"
	"strings"
	"testing"

	"go.opentelemetry.io/otel/attribute"
	"go.opentelemetry.io/otel/codes"
	sdktrace "go.opentelemetry.io/otel/sdk/trace"
	"go.opentelemetry.io/otel/sdk/trace/tracetest"
	"go.opentelemetry.io/otel/trace"

	"github.com/nightCode42/plux3/backend/internal/observability"
)

// recordSpans has a process that does not run yet give all its spans to r,
// whatever a caller says of sampling. It does nothing when r is nil.
func recordSpans(t *observability.Tracer, r *tracetest.SpanRecorder) {
	if r == nil {
		return
	}
	t.Tracer = sdktrace.NewTracerProvider(sdktrace.WithSpanProcessor(r), sdktrace.WithSampler(sdktrace.AlwaysSample())).Tracer("plux-server")
}

// spanText is everything of a span that a person wrote or a request could reach:
// its name, attributes, events, links, status and trace state. Identifiers and
// times are left out, because their digits could look like an amount.
func spanText(s sdktrace.ReadOnlySpan) string {
	var out strings.Builder
	attributes := func(all []attribute.KeyValue) {
		for _, a := range all {
			fmt.Fprintf(&out, "%s=%s\n", a.Key, a.Value.String())
		}
	}
	fmt.Fprintf(&out, "%s\n%s\n%s\n%s\n", s.Name(), s.Status().Description, s.SpanContext().TraceState(), s.Parent().TraceState())
	attributes(s.Attributes())
	for _, e := range s.Events() {
		out.WriteString(e.Name + "\n")
		attributes(e.Attributes)
	}
	for _, l := range s.Links() {
		out.WriteString(l.SpanContext.TraceState().String() + "\n")
		attributes(l.Attributes)
	}
	return out.String()
}

// Verifies: SEC-092.
// The search for secrets in spans sees every place that can hold one.
func TestSpanTextHoldsEveryPlace_SEC_092(t *testing.T) {
	t.Parallel()
	const secret = "739184620571"
	state, err := trace.ParseTraceState("vendor=" + secret)
	if err != nil {
		t.Fatal(err)
	}
	for name, leak := range map[string]func(trace.Tracer){
		"name":      func(tr trace.Tracer) { tr.Start(t.Context(), "check "+secret) },
		"attribute": func(tr trace.Tracer) { tr.Start(t.Context(), "x", trace.WithAttributes(attribute.String("a", secret))) },
		"number": func(tr trace.Tracer) {
			tr.Start(t.Context(), "x", trace.WithAttributes(attribute.Int64("a", 739184620571)))
		},
		"list": func(tr trace.Tracer) {
			tr.Start(t.Context(), "x", trace.WithAttributes(attribute.StringSlice("a", []string{"b", secret})))
		},
		"event": func(tr trace.Tracer) {
			_, s := tr.Start(t.Context(), "x")
			s.AddEvent(secret)
		},
		"error": func(tr trace.Tracer) {
			_, s := tr.Start(t.Context(), "x")
			s.RecordError(errors.New("refused " + secret))
		},
		"status": func(tr trace.Tracer) {
			_, s := tr.Start(t.Context(), "x")
			s.SetStatus(codes.Error, secret)
		},
		"link": func(tr trace.Tracer) {
			tr.Start(t.Context(), "x", trace.WithLinks(trace.Link{Attributes: []attribute.KeyValue{attribute.String("a", secret)}}))
		},
		"trace state": func(tr trace.Tracer) {
			from := trace.NewSpanContext(trace.SpanContextConfig{TraceID: trace.TraceID{1}, SpanID: trace.SpanID{1}, TraceState: state})
			tr.Start(trace.ContextWithRemoteSpanContext(t.Context(), from), "x")
		},
	} {
		tracer, spans := &observability.Tracer{}, tracetest.NewSpanRecorder()
		recordSpans(tracer, spans)
		leak(tracer.Tracer)
		if all := spans.Started(); len(all) != 1 || !strings.Contains(spanText(all[0]), secret) {
			t.Errorf("%s: the secret is not found in the %d spans", name, len(all))
		}
	}
}
