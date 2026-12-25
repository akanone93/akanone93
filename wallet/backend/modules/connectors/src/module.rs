// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations.

use core::fmt::Write as _;
use core::time::Duration;
use std::sync::{Arc, Mutex, PoisonError};

use aws_lc_rs::hmac;
use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::{At, Context};
use kit_flow::Boundaries;
use kit_ids::{Clock, Random};
use tokio::task::JoinSet;

use crate::fault::{halt, refusal};
use crate::once::{held, taken};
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
    /// Where the program can stop; a test is told of each place (`VER-050`).
    pub(crate) boundaries: Boundaries,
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
        Self::with_boundaries(clock, random, ports, content_key, Boundaries::default())
    }

    /// The same, with the register that is told of each step boundary.
    #[must_use]
    pub fn with_boundaries(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        ports: Arc<dyn Ports>,
        content_key: &[u8; 32],
        boundaries: Boundaries,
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
            boundaries,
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

impl ConnectorApi for ConnectorModule {
    type Store = DbStore;

    async fn store_call(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::StoreCall>,
        request: StoreCallRequest,
    ) -> Result<StoreCallResponse, Refusal<ConnectorError>> {
        let once = taken!(self, tx, admitted, request);
        let call = self.store(tx, admitted, request).await.map_err(refusal)?;
        let answer = StoreCallResponse { call };
        once.keep(tx, Some(&answer)).await.map_err(refusal)?;
        Ok(answer)
    }

    async fn call_direct(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CallDirect>,
        request: CallDirectRequest,
    ) -> Result<CallDirectResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let done = self.direct(ctx, admitted, request).await;
        self.ended(ctx, &once, done.as_ref().ok(), false).await;
        done
    }

    async fn get_call(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCall>,
        request: GetCallRequest,
    ) -> Result<GetCallResponse, Refusal<ConnectorError>> {
        let module = admitted.principal().calling_module();
        let call = self.call_of(ctx, module, &request.call_id).await;
        Ok(GetCallResponse {
            call: call.map_err(refusal)?,
        })
    }

    async fn enquire(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Enquire>,
        request: EnquireRequest,
    ) -> Result<EnquireResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let module = admitted.principal().calling_module();
        let call = self.ask(ctx, module, request.call_id.as_str()).await;
        let done = call.map_err(halt).map(|call| EnquireResponse { call });
        self.ended(ctx, &once, done.as_ref().ok(), true).await;
        done
    }

    async fn close_call(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CloseCall>,
        request: CloseCallRequest,
    ) -> Result<CloseCallResponse, Refusal<ConnectorError>> {
        let once = taken!(self, tx, admitted, request);
        let module = admitted.principal().calling_module();
        let call = self.close(tx, module, request).await.map_err(refusal)?;
        let answer = CloseCallResponse { call };
        once.keep(tx, Some(&answer)).await.map_err(refusal)?;
        Ok(answer)
    }

    async fn repeat_hand_over(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RepeatHandOver>,
        request: RepeatHandOverRequest,
    ) -> Result<RepeatHandOverResponse, Refusal<ConnectorError>> {
        let once = taken!(self, tx, admitted, request);
        self.repeated(tx, &request).await.map_err(refusal)?;
        let answer = RepeatHandOverResponse { queued: true };
        once.keep(tx, Some(&answer)).await.map_err(refusal)?;
        Ok(answer)
    }

    async fn receive_callback(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReceiveCallback>,
        request: ReceiveCallbackRequest,
    ) -> Result<ReceiveCallbackResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let done = Ok(self.received(ctx, request).await);
        // Only an acknowledgement that names no person is given again.
        let kept = done.as_ref().ok();
        let kept = kept.filter(|a| a.status == 200 && a.body_parts.is_empty());
        self.ended(ctx, &once, kept, true).await;
        done
    }

    async fn deliver(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Deliver>,
        request: DeliverRequest,
    ) -> Result<DeliverResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let done = self.delivered(ctx, request).await.map_err(halt);
        self.ended(ctx, &once, done.as_ref().ok(), true).await;
        done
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
        let once = taken!(self, tx, admitted, request);
        let item = self.decided(tx, admitted, &request).await;
        let answer = DecideOpenItemResponse {
            item: item.map_err(refusal)?,
        };
        once.keep(tx, Some(&answer)).await.map_err(refusal)?;
        Ok(answer)
    }

    async fn add_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddFile>,
        request: AddFileRequest,
    ) -> Result<AddFileResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let by = admitted.principal().name();
        let file = self.added_file(ctx, &by, &request).await.map_err(halt);
        let done = file.map(|file| AddFileResponse { file });
        self.ended(ctx, &once, done.as_ref().ok(), true).await;
        done
    }

    async fn list_calls(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListCalls>,
        request: ListCallsRequest,
    ) -> Result<ListCallsResponse, Refusal<ConnectorError>> {
        let module = admitted.principal().calling_module();
        self.calls(ctx, module, &request).await.map_err(refusal)
    }

    async fn list_connectors(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListConnectors>,
        request: ListConnectorsRequest,
    ) -> Result<ListConnectorsResponse, Refusal<ConnectorError>> {
        self.connectors(ctx, &request).await.map_err(refusal)
    }

    async fn start_conformance(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartConformance>,
        request: StartConformanceRequest,
    ) -> Result<StartConformanceResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let report = self.conformance(ctx, request).await;
        let done = report.map(|report| StartConformanceResponse { report });
        self.ended(ctx, &once, done.as_ref().ok(), true).await;
        done
    }

    async fn get_report(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetReport>,
        request: GetReportRequest,
    ) -> Result<GetReportResponse, Refusal<ConnectorError>> {
        let report = self.report(ctx, request.report_id.as_str()).await;
        Ok(GetReportResponse {
            report: report.map_err(refusal)?,
        })
    }

    async fn list_reports(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListReports>,
        request: ListReportsRequest,
    ) -> Result<ListReportsResponse, Refusal<ConnectorError>> {
        self.reports(ctx, &request).await.map_err(refusal)
    }

    async fn import_report(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ImportReport>,
        request: ImportReportRequest,
    ) -> Result<ImportReportResponse, Refusal<ConnectorError>> {
        let once = taken!(self, tx, admitted, request);
        let report = self.imported(tx, request.report).await;
        let answer = ImportReportResponse {
            report: report.map_err(refusal)?,
        };
        once.keep(tx, Some(&answer)).await.map_err(refusal)?;
        Ok(answer)
    }

    async fn get_file(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetFile>,
        request: GetFileRequest,
    ) -> Result<GetFileResponse, Refusal<ConnectorError>> {
        let file = self.file(ctx, request.file_id.as_str()).await;
        Ok(GetFileResponse {
            file: file.map_err(refusal)?,
        })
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
        admitted: &Admitted<op::OpenMessage>,
        request: OpenMessageRequest,
    ) -> Result<OpenMessageResponse, Refusal<ConnectorError>> {
        // The messages are never kept: a repeat reads them again.
        let once = self.once(admitted, &request).map_err(refusal)?;
        once.kept::<OpenMessageResponse>(tx)
            .await
            .map_err(refusal)?;
        let messages = Self::messages(tx, &request).await.map_err(refusal)?;
        let answer = OpenMessageResponse { messages };
        once.keep::<OpenMessageResponse>(tx, None)
            .await
            .map_err(refusal)?;
        Ok(answer)
    }

    async fn rotate_credential(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RotateCredential>,
        request: RotateCredentialRequest,
    ) -> Result<RotateCredentialResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let credential = self.rotate(ctx, admitted, request).await;
        let done = credential.map(|credential| RotateCredentialResponse { credential });
        self.ended(ctx, &once, done.as_ref().ok(), true).await;
        done
    }

    async fn put_target(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutTarget>,
        request: PutTargetRequest,
    ) -> Result<PutTargetResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let module = admitted.principal().calling_module();
        let target = self.put_one(ctx, module, request).await;
        let done = target.map(|target| PutTargetResponse { target });
        self.ended(ctx, &once, done.as_ref().ok(), true).await;
        done
    }

    async fn test_target(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::TestTarget>,
        request: TestTargetRequest,
    ) -> Result<TestTargetResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let module = admitted.principal().calling_module();
        let reference = request.target_ref.as_str();
        let target = self.change_target(ctx, module, reference, false).await;
        let done = target.map(|target| TestTargetResponse { target });
        self.ended(ctx, &once, done.as_ref().ok(), true).await;
        done
    }

    async fn remove_target(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveTarget>,
        request: RemoveTargetRequest,
    ) -> Result<RemoveTargetResponse, Halt<ConnectorError>> {
        let once = held!(self, ctx, admitted, request);
        let module = admitted.principal().calling_module();
        let reference = request.target_ref.as_str();
        let target = self.change_target(ctx, module, reference, true).await;
        let done = target.map(|target| RemoveTargetResponse { target });
        self.ended(ctx, &once, done.as_ref().ok(), true).await;
        done
    }

    async fn get_target(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetTarget>,
        request: GetTargetRequest,
    ) -> Result<GetTargetResponse, Refusal<ConnectorError>> {
        let module = admitted.principal().calling_module();
        let target = self
            .one_target(ctx, module, request.target_ref.as_str())
            .await;
        Ok(GetTargetResponse {
            target: target.map_err(refusal)?,
        })
    }

    async fn pause(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Pause>,
        request: PauseRequest,
    ) -> Result<PauseResponse, Refusal<ConnectorError>> {
        let once = taken!(self, tx, admitted, request);
        let by = admitted.principal().name();
        let connector = self.paused(tx, &by, request).await.map_err(refusal)?;
        let answer = PauseResponse { connector };
        once.keep(tx, Some(&answer)).await.map_err(refusal)?;
        Ok(answer)
    }

    async fn resume(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Resume>,
        request: ResumeRequest,
    ) -> Result<ResumeResponse, Refusal<ConnectorError>> {
        let once = taken!(self, tx, admitted, request);
        let by = admitted.principal().name();
        let connector = self.resumed(tx, &by, &request).await.map_err(refusal)?;
        let answer = ResumeResponse { connector };
        once.keep(tx, Some(&answer)).await.map_err(refusal)?;
        Ok(answer)
    }

    async fn get_health(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetHealth>,
        request: GetHealthRequest,
    ) -> Result<GetHealthResponse, Refusal<ConnectorError>> {
        let connector = self.status(ctx, request.connector_id.as_str()).await;
        Ok(GetHealthResponse {
            connector: connector.map_err(refusal)?,
        })
    }

    async fn list_routes(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListRoutes>,
        request: ListRoutesRequest,
    ) -> Result<ListRoutesResponse, Refusal<ConnectorError>> {
        let routes = self.routes(ctx, request.r#type.as_str()).await;
        Ok(ListRoutesResponse {
            routes: routes.map_err(refusal)?,
        })
    }
}
