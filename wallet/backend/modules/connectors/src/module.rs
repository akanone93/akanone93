// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations. One that is not built yet answers `FeatureDisabled`: its
//! line leaves the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use core::fmt::Write as _;
use core::time::Duration;
use std::sync::Arc;

use aws_lc_rs::hmac;
use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_ids::{Clock, Random};

use crate::fault::refusal;
use crate::outside::Ports;
use crate::{
    AddFileRequest, AddFileResponse, CallDirectRequest, CallDirectResponse, CloseCallRequest,
    CloseCallResponse, ConnectorApi, ConnectorError, DecideOpenItemRequest, DecideOpenItemResponse,
    DeliverRequest, DeliverResponse, EnquireRequest, EnquireResponse, GetCallRequest,
    GetCallResponse, GetFileRequest, GetFileResponse, GetHealthRequest, GetHealthResponse,
    GetReportRequest, GetReportResponse, GetTargetRequest, GetTargetResponse, ImportReportRequest,
    ImportReportResponse, ListCallsRequest, ListCallsResponse, ListConnectorsRequest,
    ListConnectorsResponse, ListFilesRequest, ListFilesResponse, ListOpenItemsRequest,
    ListOpenItemsResponse, ListReportsRequest, ListReportsResponse, ListRoutesRequest,
    ListRoutesResponse, OpenMessageRequest, OpenMessageResponse, PauseRequest, PauseResponse,
    PutTargetRequest, PutTargetResponse, ReceiveCallbackRequest, ReceiveCallbackResponse,
    RemoveTargetRequest, RemoveTargetResponse, RepeatHandOverRequest, RepeatHandOverResponse,
    ResumeRequest, ResumeResponse, RotateCredentialRequest, RotateCredentialResponse,
    StartConformanceRequest, StartConformanceResponse, StoreCallRequest, StoreCallResponse,
    TestTargetRequest, TestTargetResponse, op,
};

/// What every instance of the part holds.
struct Inner {
    clock: Arc<dyn Clock>,
    #[expect(dead_code, reason = "used by the calls")]
    random: Arc<dyn Random>,
    ports: Arc<dyn Ports>,
    hash: hmac::Key,
}

/// The module on its database. A clone is the same module.
#[derive(Clone)]
pub struct ConnectorModule(Arc<Inner>);

impl ConnectorModule {
    /// A module with its clock, its source of random bytes, the parts around it and the key of
    /// the cell with which the content of a request is hashed (`CNX-021`).
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        ports: Arc<dyn Ports>,
        content_key: &[u8; 32],
    ) -> Self {
        let hash = hmac::Key::new(hmac::HMAC_SHA256, content_key);
        Self(Arc::new(Inner {
            clock,
            random,
            ports,
            hash,
        }))
    }

    /// The keyed hash of a content in canonical JSON, as the owner of a call has to give it.
    #[must_use]
    pub fn content_hash<'a>(&self, parts: impl Iterator<Item = &'a str>) -> String {
        let mut context = hmac::Context::with_key(&self.0.hash);
        parts.for_each(|part| context.update(part.as_bytes()));
        let tag = context.sign();
        hex(tag.as_ref())
    }

    pub(crate) fn now(&self) -> At {
        At(self.0.clock.now())
    }

    pub(crate) fn ports(&self) -> &dyn Ports {
        &*self.0.ports
    }
}

/// The longest wait for a health check.
pub(crate) const CHECK_TIME: Duration = Duration::from_secs(5);

/// The lower-case hexadecimal form.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing into a String cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<ConnectorError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled))
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<ConnectorError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled))
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<ConnectorError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    (
        built { $($built:item)* }
        $($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+
    ) => {
        impl ConnectorApi for ConnectorModule {
            type Store = DbStore;

            $($built)*
            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    built {
        async fn get_health(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::GetHealth>,
            request: GetHealthRequest,
        ) -> Result<GetHealthResponse, Refusal<ConnectorError>> {
            let connector = self.status(ctx, request.connector_id.as_str()).await;
            Ok(GetHealthResponse { connector: connector.map_err(refusal)? })
        }

        async fn list_routes(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::ListRoutes>,
            request: ListRoutesRequest,
        ) -> Result<ListRoutesResponse, Refusal<ConnectorError>> {
            let routes = self.routes(ctx, request.r#type.as_str()).await;
            Ok(ListRoutesResponse { routes: routes.map_err(refusal)? })
        }
    }
    writes store_call(op::StoreCall, StoreCallRequest) -> StoreCallResponse;
    acts call_direct(op::CallDirect, CallDirectRequest) -> CallDirectResponse;
    acts enquire(op::Enquire, EnquireRequest) -> EnquireResponse;
    writes close_call(op::CloseCall, CloseCallRequest) -> CloseCallResponse;
    reads get_call(op::GetCall, GetCallRequest) -> GetCallResponse;
    reads list_calls(op::ListCalls, ListCallsRequest) -> ListCallsResponse;
    acts put_target(op::PutTarget, PutTargetRequest) -> PutTargetResponse;
    acts test_target(op::TestTarget, TestTargetRequest) -> TestTargetResponse;
    acts remove_target(op::RemoveTarget, RemoveTargetRequest) -> RemoveTargetResponse;
    reads get_target(op::GetTarget, GetTargetRequest) -> GetTargetResponse;
    acts receive_callback(op::ReceiveCallback, ReceiveCallbackRequest) -> ReceiveCallbackResponse;
    acts deliver(op::Deliver, DeliverRequest) -> DeliverResponse;
    reads list_connectors(op::ListConnectors, ListConnectorsRequest) -> ListConnectorsResponse;
    reads list_files(op::ListFiles, ListFilesRequest) -> ListFilesResponse;
    reads get_file(op::GetFile, GetFileRequest) -> GetFileResponse;
    reads list_open_items(op::ListOpenItems, ListOpenItemsRequest) -> ListOpenItemsResponse;
    writes open_message(op::OpenMessage, OpenMessageRequest) -> OpenMessageResponse;
    writes add_file(op::AddFile, AddFileRequest) -> AddFileResponse;
    writes decide_open_item(op::DecideOpenItem, DecideOpenItemRequest) -> DecideOpenItemResponse;
    writes repeat_hand_over(op::RepeatHandOver, RepeatHandOverRequest) -> RepeatHandOverResponse;
    writes pause(op::Pause, PauseRequest) -> PauseResponse;
    writes resume(op::Resume, ResumeRequest) -> ResumeResponse;
    acts rotate_credential(op::RotateCredential, RotateCredentialRequest) -> RotateCredentialResponse;
    acts start_conformance(op::StartConformance, StartConformanceRequest) -> StartConformanceResponse;
    reads get_report(op::GetReport, GetReportRequest) -> GetReportResponse;
    reads list_reports(op::ListReports, ListReportsRequest) -> ListReportsResponse;
    writes import_report(op::ImportReport, ImportReportRequest) -> ImportReportResponse;
}
