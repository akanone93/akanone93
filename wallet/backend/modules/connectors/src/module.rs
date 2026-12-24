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
use std::sync::{Arc, Mutex, PoisonError};

use aws_lc_rs::hmac;
use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_ids::{Clock, Random};
use tokio::task::JoinSet;

use crate::fault::{halt, refusal};
use crate::outside::Ports;
use crate::slots::Slots;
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
pub(crate) struct Inner {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    ports: Arc<dyn Ports>,
    hash: hmac::Key,
    pub(crate) sealer: crate::seal::Sealer,
    /// Sends that are still under way; they end with the module.
    under_way: Mutex<JoinSet<()>>,
    pub(crate) load: Slots,
}

/// The module on its database. A clone is the same module.
#[derive(Clone)]
pub struct ConnectorModule(pub(crate) Arc<Inner>);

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
        let sealer = crate::seal::Sealer::derived(&hash);
        Self(Arc::new(Inner {
            clock,
            random,
            ports,
            hash,
            sealer,
            under_way: Mutex::default(),
            load: Slots::default(),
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

    /// Keeps a task until it ends and forgets those that have ended.
    pub(crate) fn keep(&self, work: impl Future<Output = ()> + Send + 'static) {
        let mut tasks = self
            .0
            .under_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        while tasks.try_join_next().is_some() {}
        tasks.spawn(work);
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
        async fn store_call(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::StoreCall>,
            request: StoreCallRequest,
        ) -> Result<StoreCallResponse, Refusal<ConnectorError>> {
            let call = self.store(tx, admitted, request).await.map_err(refusal)?;
            Ok(StoreCallResponse { call })
        }

        async fn call_direct(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::CallDirect>,
            request: CallDirectRequest,
        ) -> Result<CallDirectResponse, Halt<ConnectorError>> {
            self.direct(ctx, admitted, request).await
        }

        async fn get_call(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::GetCall>,
            request: GetCallRequest,
        ) -> Result<GetCallResponse, Refusal<ConnectorError>> {
            let module = admitted.principal().calling_module();
            let call = self.call_of(ctx, module, &request.call_id).await;
            Ok(GetCallResponse { call: call.map_err(refusal)? })
        }

        async fn enquire(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::Enquire>,
            request: EnquireRequest,
        ) -> Result<EnquireResponse, Halt<ConnectorError>> {
            let module = admitted.principal().calling_module();
            let call = self.ask(ctx, module, request.call_id.as_str()).await;
            Ok(EnquireResponse { call: call.map_err(halt)? })
        }

        async fn close_call(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::CloseCall>,
            request: CloseCallRequest,
        ) -> Result<CloseCallResponse, Refusal<ConnectorError>> {
            let module = admitted.principal().calling_module();
            let call = self.close(tx, module, request).await.map_err(refusal)?;
            Ok(CloseCallResponse { call })
        }

        async fn repeat_hand_over(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<op::RepeatHandOver>,
            request: RepeatHandOverRequest,
        ) -> Result<RepeatHandOverResponse, Refusal<ConnectorError>> {
            self.repeated(tx, &request).await.map_err(refusal)?;
            Ok(RepeatHandOverResponse { queued: true })
        }

        async fn receive_callback(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::ReceiveCallback>,
            request: ReceiveCallbackRequest,
        ) -> Result<ReceiveCallbackResponse, Halt<ConnectorError>> {
            Ok(self.received(ctx, request).await)
        }

        async fn deliver(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::Deliver>,
            request: DeliverRequest,
        ) -> Result<DeliverResponse, Halt<ConnectorError>> {
            self.delivered(ctx, request).await.map_err(halt)
        }

        async fn list_open_items(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::ListOpenItems>,
            request: ListOpenItemsRequest,
        ) -> Result<ListOpenItemsResponse, Refusal<ConnectorError>> {
            self.items(ctx, request).await.map_err(refusal)
        }

        async fn decide_open_item(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::DecideOpenItem>,
            request: DecideOpenItemRequest,
        ) -> Result<DecideOpenItemResponse, Refusal<ConnectorError>> {
            let item = self.decided(tx, admitted, &request).await;
            Ok(DecideOpenItemResponse { item: item.map_err(refusal)? })
        }

        async fn add_file(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::AddFile>,
            request: AddFileRequest,
        ) -> Result<AddFileResponse, Refusal<ConnectorError>> {
            let by = admitted.principal().name();
            let file = self.added_file(tx, &by, &request).await.map_err(refusal)?;
            Ok(AddFileResponse { file })
        }

        async fn get_file(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::GetFile>,
            request: GetFileRequest,
        ) -> Result<GetFileResponse, Refusal<ConnectorError>> {
            let file = self.file(ctx, request.file_id.as_str()).await;
            Ok(GetFileResponse { file: file.map_err(refusal)? })
        }

        async fn list_files(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::ListFiles>,
            request: ListFilesRequest,
        ) -> Result<ListFilesResponse, Refusal<ConnectorError>> {
            self.files(ctx, &request).await.map_err(refusal)
        }

        async fn open_message(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<op::OpenMessage>,
            request: OpenMessageRequest,
        ) -> Result<OpenMessageResponse, Refusal<ConnectorError>> {
            let messages = Self::messages(tx, &request).await.map_err(refusal)?;
            Ok(OpenMessageResponse { messages })
        }

        async fn rotate_credential(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::RotateCredential>,
            request: RotateCredentialRequest,
        ) -> Result<RotateCredentialResponse, Halt<ConnectorError>> {
            let credential = self.rotate(ctx, admitted, request).await?;
            Ok(RotateCredentialResponse { credential })
        }

        async fn put_target(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::PutTarget>,
            request: PutTargetRequest,
        ) -> Result<PutTargetResponse, Halt<ConnectorError>> {
            let module = admitted.principal().calling_module();
            let target = self.put_one(ctx, module, request).await?;
            Ok(PutTargetResponse { target })
        }

        async fn test_target(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::TestTarget>,
            request: TestTargetRequest,
        ) -> Result<TestTargetResponse, Halt<ConnectorError>> {
            let module = admitted.principal().calling_module();
            let reference = request.target_ref.as_str();
            let target = self.change_target(ctx, module, reference, false).await?;
            Ok(TestTargetResponse { target })
        }

        async fn remove_target(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::RemoveTarget>,
            request: RemoveTargetRequest,
        ) -> Result<RemoveTargetResponse, Halt<ConnectorError>> {
            let module = admitted.principal().calling_module();
            let reference = request.target_ref.as_str();
            let target = self.change_target(ctx, module, reference, true).await?;
            Ok(RemoveTargetResponse { target })
        }

        async fn get_target(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::GetTarget>,
            request: GetTargetRequest,
        ) -> Result<GetTargetResponse, Refusal<ConnectorError>> {
            let module = admitted.principal().calling_module();
            let target = self.one_target(ctx, module, request.target_ref.as_str()).await;
            Ok(GetTargetResponse { target: target.map_err(refusal)? })
        }

        async fn pause(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::Pause>,
            request: PauseRequest,
        ) -> Result<PauseResponse, Refusal<ConnectorError>> {
            let by = admitted.principal().name();
            let connector = self.paused(tx, &by, request).await.map_err(refusal)?;
            Ok(PauseResponse { connector })
        }

        async fn resume(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::Resume>,
            request: ResumeRequest,
        ) -> Result<ResumeResponse, Refusal<ConnectorError>> {
            let by = admitted.principal().name();
            let connector = self.resumed(tx, &by, &request).await.map_err(refusal)?;
            Ok(ResumeResponse { connector })
        }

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
    reads list_calls(op::ListCalls, ListCallsRequest) -> ListCallsResponse;
    reads list_connectors(op::ListConnectors, ListConnectorsRequest) -> ListConnectorsResponse;
    acts start_conformance(op::StartConformance, StartConformanceRequest) -> StartConformanceResponse;
    reads get_report(op::GetReport, GetReportRequest) -> GetReportResponse;
    reads list_reports(op::ListReports, ListReportsRequest) -> ListReportsResponse;
    writes import_report(op::ImportReport, ImportReportRequest) -> ImportReportResponse;
}
