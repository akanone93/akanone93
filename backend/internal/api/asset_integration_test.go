// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api_test

import (
	"bytes"
	"context"
	"errors"
	"image"
	"image/png"
	"io"
	"strings"
	"testing"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
)

// Verifies: SRV-060.
// An asset is uploaded in chunks over a client stream, listed, read with
// links, and deleted; the stream is authenticated like any call.
func TestAssetServiceEndToEnd(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	_, invitation, err := w.auth.Bootstrap(ctx, "admin@example.com")
	if err != nil {
		t.Fatal(err)
	}
	must(w.identity.AcceptInvitation(ctx, connect.NewRequest(&pluxv1.AcceptInvitationRequest{
		Invitation: invitation, DisplayName: "Admin", Password: "correct horse battery",
	})))(t)
	admin := w.signIn(t, "admin@example.com")
	admin.org = must(w.org.CreateOrganization(ctx, req(admin, &pluxv1.CreateOrganizationRequest{Key: "acme", Name: "Acme"})))(t).GetOrganization().GetId()
	app := must(w.app.CreateApp(ctx, req(admin, &pluxv1.CreateAppRequest{Key: "demo", Name: "Demo"})))(t).GetApp().GetId()
	must(w.plugin.AcquireLock(ctx, req(admin, &pluxv1.AcquireLockRequest{AppId: app, Session: "s"})))(t)

	var img bytes.Buffer
	if err := png.Encode(&img, image.NewNRGBA(image.Rect(0, 0, 16, 16))); err != nil {
		t.Fatal(err)
	}
	upload := func(c caller, name string, data []byte) (*connect.Response[pluxv1.UploadAssetResponse], error) {
		stream := w.asset.UploadAsset(ctx)
		stream.RequestHeader().Set("Cookie", c.cookie)
		stream.RequestHeader().Set("X-CSRF-Token", c.csrf)
		stream.RequestHeader().Set("X-Plux-Organization", c.org)
		for i := 0; i < len(data); i += 64 {
			m := &pluxv1.UploadAssetRequest{Chunk: data[i:min(i+64, len(data))]}
			if i == 0 {
				m.AppId, m.Name, m.Session = app, name, "s"
			}
			if err := stream.Send(m); err != nil && !errors.Is(err, io.EOF) {
				t.Fatal(err)
			}
		}
		return stream.CloseAndReceive()
	}
	res, err := upload(admin, "images/logo.png", img.Bytes())
	if err != nil {
		t.Fatalf("UploadAsset: %v", err)
	}
	a := res.Msg.GetAsset()
	if a.GetMediaType() != "image/png" || a.GetProcessing() != "pending" || a.GetWidth() != 16 {
		t.Errorf("uploaded %+v", a)
	}
	if _, err := upload(caller{}, "images/x.png", img.Bytes()); codeOf(err) != connect.CodeUnauthenticated {
		t.Errorf("an anonymous upload: %v", err)
	}
	if _, err := upload(admin, "images/x.png", []byte("not an image")); codeOf(err) != connect.CodeInvalidArgument {
		t.Errorf("an unknown type: %v", err)
	}
	// Video and audio are assets (AST-005, ADR-0122): typed from their bytes,
	// their metadata removed, ready at once (no variants).
	clip := []byte("\x00\x00\x00\x14ftypisom\x00\x00\x02\x00isom\x00\x00\x00\x16udtaFilmed in Oslo\x00\x00\x00\x0emdatframes")
	v, err := upload(admin, "media/clip.mp4", clip)
	if err != nil {
		t.Fatalf("UploadAsset video: %v", err)
	}
	if va := v.Msg.GetAsset(); va.GetMediaType() != "video/mp4" || va.GetProcessing() != "ready" || va.GetSize() != int64(len(clip)) {
		t.Errorf("the video: %s %s %d bytes", va.GetMediaType(), va.GetProcessing(), va.GetSize())
	}
	frames := bytes.Repeat([]byte{0xff, 0xfb, 0x90, 0x64}, 32)
	sound := append(append([]byte("ID3\x04\x00\x00\x00\x00\x00\x06TIT2ab"), frames...), append([]byte("TAG"), make([]byte, 125)...)...)
	s, err := upload(admin, "media/sound.mp3", sound)
	if err != nil {
		t.Fatalf("UploadAsset audio: %v", err)
	}
	if sa := s.Msg.GetAsset(); sa.GetMediaType() != "audio/mpeg" || sa.GetSize() != int64(len(frames)) {
		t.Errorf("the audio: %s, %d bytes, want its %d bytes of frames", sa.GetMediaType(), sa.GetSize(), len(frames))
	}
	got := must(w.asset.GetAsset(ctx, req(admin, &pluxv1.GetAssetRequest{Id: a.GetId()})))(t).GetAsset()
	if got.GetSha256() != a.GetSha256() || got.GetName() != "images/logo.png" {
		t.Errorf("GetAsset = %+v", got)
	}
	// Before processing, the only form is the stored file; after, the processed forms come first, named as
	// asset.proto names them, and the stored file last.
	if kinds := variantKinds(got); kinds != "original" || got.GetVariants()[0].GetArtifact().GetSha256() != a.GetSha256() {
		t.Errorf("forms before processing: %s", kinds)
	}
	w.runPublishes(t)
	got = must(w.asset.GetAsset(ctx, req(admin, &pluxv1.GetAssetRequest{Id: a.GetId()})))(t).GetAsset()
	if kinds := variantKinds(got); !strings.HasPrefix(kinds, "webp") || !strings.HasSuffix(kinds, ",original") || strings.Contains(kinds, "/") {
		t.Errorf("forms after processing: %s", kinds)
	}
	list := must(w.asset.ListAssets(ctx, req(admin, &pluxv1.ListAssetsRequest{AppId: app})))(t)
	// The image, the video and the audio uploaded above.
	if len(list.GetAssets()) != 3 {
		t.Errorf("ListAssets = %+v", list)
	}
	if _, err := w.asset.ListAssets(ctx, req(admin, &pluxv1.ListAssetsRequest{AppId: app, PluginId: app})); codeOf(err) != connect.CodeInvalidArgument {
		t.Errorf("a plugin's assets: %v", err)
	}
	must(w.asset.DeleteAsset(ctx, req(admin, &pluxv1.DeleteAssetRequest{Id: a.GetId(), Session: "s"})))(t)
	if _, err := w.asset.GetAsset(ctx, req(admin, &pluxv1.GetAssetRequest{Id: a.GetId()})); codeOf(err) != connect.CodeNotFound {
		t.Errorf("a deleted asset: %v", err)
	}
}

// variantKinds lists the kinds of an asset's forms, in order.
func variantKinds(a *pluxv1.Asset) string {
	kinds := make([]string, 0, len(a.GetVariants()))
	for _, v := range a.GetVariants() {
		kinds = append(kinds, v.GetKind())
	}
	return strings.Join(kinds, ",")
}
