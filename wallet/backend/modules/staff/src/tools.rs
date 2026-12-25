// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tools that use the sign-in (STF-050) and the quarterly confirmation of rights (STF-024).
//! The provider itself is not built: it would sign tokens.

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Admitted, Code, UuidText, WebAddress};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use proofs::PersonKey;

use crate::changes::tell;
use crate::common::{answer, digest_of, number, reference_of, row_of, said, staff_id, uuid_text};
use crate::drafts::open_change;
use crate::fault::Fault;
use crate::module::{Core, asking, staff_row, standing, two};
use crate::persons::next_page;
use crate::queries::{
    Client, ClientText, Decide, HoldsHere, ListClientsPage, ListReviewsPage, PutClientNow, Review,
    ReviewRow,
};
use crate::webauthn::{decode, encode};
use crate::{
    DecideReviewRequest, DecideReviewResponse, ListClientsRequest, ListClientsResponse,
    ListReviewsRequest, ListReviewsResponse, Outside, PutClientRequest, PutClientResponse,
    StaffClient, StaffError, StaffEvent, StaffGroup, StaffReview, StaffReviewDecision,
    StaffRightsChanged, op,
};

type ClientRow = (RowId, String, Vec<String>, Vec<String>, Vec<u8>, i64);

fn client_view(row: ClientRow) -> Result<StaffClient, Fault> {
    let (client, name, addresses, groups, key, version) = row;
    let addresses = addresses
        .iter()
        .map(|a| WebAddress::parse(a).map_err(|_| Fault::Damaged));
    let groups = groups
        .iter()
        .map(|g| StaffGroup::of(g).ok_or(Fault::Damaged));
    Ok(StaffClient {
        id: uuid_text(client)?,
        name: Code::parse(&name).map_err(|_| Fault::Damaged)?,
        redirect_addresses: addresses.collect::<Result<_, _>>()?,
        groups: groups.collect::<Result<_, _>>()?,
        public_key: encode(&key).ok_or(Fault::Damaged)?,
        etag: number(version)?,
    })
}

/// What a request says about a tool, in the one order that is signed.
struct Tool<'a> {
    name: &'a str,
    addresses: Vec<&'a str>,
    groups: Vec<&'static str>,
    key: Vec<u8>,
}

impl<'a> Tool<'a> {
    fn of(request: &'a PutClientRequest) -> Result<Self, Fault> {
        let name = request.name.as_str();
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
        if !(2..=40).contains(&name.len()) || !name.bytes().all(plain) {
            return Err(Fault::invalid("name"));
        }
        let mut addresses: Vec<&str> = request
            .redirect_addresses
            .iter()
            .map(WebAddress::as_str)
            .collect();
        addresses.sort_unstable();
        addresses.dedup();
        if !(1..=10).contains(&addresses.len()) {
            return Err(Fault::invalid("redirect_addresses"));
        }
        let mut groups: Vec<_> = request.groups.iter().map(|g| g.code()).collect();
        groups.sort_unstable();
        groups.dedup();
        let key = decode(&request.public_key).filter(|key| PersonKey::new(key).is_ok());
        if groups.is_empty() {
            return Err(Fault::invalid("groups"));
        }
        Ok(Self {
            name,
            addresses,
            groups,
            key: key.ok_or(Fault::invalid("public_key"))?,
        })
    }

    async fn text(&self, tx: &mut Tx<'_>, client: RowId) -> Result<String, Fault> {
        let params = (
            client,
            self.name,
            self.addresses.as_slice(),
            self.groups.as_slice(),
            self.key.as_slice(),
        );
        said(tx.optional::<ClientText>(params).await?)
    }
}

impl<O: Outside + 'static> Core<O> {
    /// The tool that the request names, with its version, which the request must know.
    async fn known(
        &self,
        tx: &mut Tx<'_>,
        request: &PutClientRequest,
    ) -> Result<(Option<RowId>, Option<i64>), Fault> {
        let given = request
            .client_id
            .as_ref()
            .map(|c| row_of(c, "client_id"))
            .transpose()?;
        let mut version = None;
        if let Some(client) = given {
            let found = tx.optional::<Client>((client,)).await?;
            version = Some(found.ok_or(Fault::General(GeneralError::NotFound))?.5);
        }
        let etag = request.etag.as_ref().map(|e| e.as_str().to_owned());
        if etag != version.map(|v| v.to_string()) {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        Ok((given, version))
    }

    /// Lets the approved change of exactly this tool act.
    async fn put_now(
        &self,
        tx: &mut Tx<'_>,
        tool: &Tool<'_>,
        (client, reference): (RowId, &str),
    ) -> Result<(), Fault> {
        self.watch(4)?;
        let params = (
            client,
            tool.name,
            tool.addresses.as_slice(),
            tool.groups.as_slice(),
            tool.key.as_slice(),
            reference,
        );
        let word = said(tx.optional::<PutClientNow>(params).await?)?;
        match word.as_str() {
            "address" => Err(Fault::invalid("redirect_addresses")),
            "taken" => Err(Fault::invalid("name")),
            word => answer(word),
        }
    }

    /// A tool is proposed first; a new one is a change of class S4 (staff.md §15).
    pub(crate) async fn put_client(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutClient>,
        request: &PutClientRequest,
    ) -> Result<PutClientResponse, Fault> {
        let (first, second) = two(admitted)?;
        let rules = self.rules(tx).await?;
        rules.fresh()?;
        standing(tx, &[first, second], None).await?;
        let tool = Tool::of(request)?;
        let (given, version) = self.known(tx, request).await?;
        // The reference leaves out a new ID, so that asking again finds the change.
        let reference = reference_of(&tool.text(tx, given.unwrap_or(RowId::new([0; 16]))).await?);
        let open = open_change(tx, "staff.PutClient", &reference).await?;
        let (client, next) = if let Some((change, ..)) = open {
            let client = given.unwrap_or(change);
            self.put_now(tx, &tool, (client, &reference)).await?;
            (client, version.unwrap_or(0).saturating_add(1))
        } else {
            let mut draft =
                self.access_draft(admitted, "staff.PutClient", (&reference, ""), None)?;
            let client = given.unwrap_or(RowId::new(draft.id.to_bytes()));
            draft.content = tool.text(tx, client).await?;
            self.open_draft(tx, &rules, draft.borrow()).await?;
            (client, version.unwrap_or(0))
        };
        Ok(PutClientResponse {
            client: StaffClient {
                id: uuid_text(client)?,
                name: request.name.clone(),
                redirect_addresses: request.redirect_addresses.clone(),
                groups: request.groups.clone(),
                public_key: request.public_key.clone(),
                etag: number(next)?,
            },
        })
    }

    pub(crate) async fn list_clients(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::ListClients>,
        request: ListClientsRequest,
    ) -> Result<ListClientsResponse, Fault> {
        let size = i64::from(request.page_size.unwrap_or(50).clamp(1, 100));
        let after = match &request.page_token {
            Some(token) => UuidText::parse(token.as_str())
                .map_err(|_| Fault::invalid("page_token"))
                .and_then(|t| row_of(&t, "page_token"))?,
            None => RowId::new([0; 16]),
        };
        let (who, _) = asking(admitted)?;
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.tools",
            "list_clients 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.ListClients"), move |tx| {
            let core = Arc::clone(&core);
            Box::pin(async move {
                core.reader::<op::ListClients>(tx, who).await?;
                let params = (after, size.saturating_add(1));
                let mut rows = tx.all::<ListClientsPage>(params).await?;
                let next = next_page(&mut rows, size, |row| {
                    uuid_text(row.0).map(|client| client.to_string())
                })?;
                let clients = rows.into_iter().map(client_view);
                Ok::<_, Fault>(ListClientsResponse {
                    clients: clients.collect::<Result<_, _>>()?,
                    next_page_token: next,
                    as_of: core.clock.now(),
                })
            })
        })
        .await
    }
}

fn review_view(row: ReviewRow) -> Result<StaffReview, Fault> {
    let (review, assignment, person, unit, right, due, reviewer, decision, decided) = row;
    let code = |word: &str| Code::parse(word).map_err(|_| Fault::Damaged);
    let decision = decision.map(|word| StaffReviewDecision::of(&word).ok_or(Fault::Damaged));
    Ok(StaffReview {
        id: uuid_text(review)?,
        assignment_id: uuid_text(assignment)?,
        person_id: staff_id(person)?,
        unit: code(&unit)?,
        right: code(&right)?,
        due_at: due.0,
        reviewer_id: reviewer.map(staff_id).transpose()?,
        decision: decision.transpose()?,
        decided_at: decided.map(|at| at.0),
    })
}

/// The unit of a head of unit, whose right counts there only.
async fn headed(tx: &mut Tx<'_>, who: RowId) -> Result<String, Fault> {
    let rights = ["wallet.staff.review"];
    let found = tx.optional::<HoldsHere>((who, &rights)).await?;
    let unit = found.filter(|row| row.0).map(|row| row.1);
    unit.ok_or_else(|| StaffError::StaffRightMissing.into())
}

impl<O: Outside + 'static> Core<O> {
    pub(crate) async fn list_reviews(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::ListReviews>,
        request: ListReviewsRequest,
    ) -> Result<ListReviewsResponse, Fault> {
        let (who, _) = asking(admitted)?;
        let size = i64::from(request.page_size.unwrap_or(50).clamp(1, 100));
        let after = match &request.page_token {
            Some(token) => UuidText::parse(token.as_str())
                .map_err(|_| Fault::invalid("page_token"))
                .and_then(|t| row_of(&t, "page_token"))?,
            None => RowId::new([0; 16]),
        };
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.tools",
            "list_reviews 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.ListReviews"), move |tx| {
            let (core, request) = (Arc::clone(&core), request.clone());
            Box::pin(async move {
                core.rules(tx).await?;
                standing(tx, &[who], None).await?;
                let unit = headed(tx, staff_row(who)).await?;
                if request.unit.is_some_and(|asked| asked.as_str() != unit) {
                    return Err(StaffError::StaffRightMissing.into());
                }
                let params = (unit.as_str(), after, size.saturating_add(1));
                let mut rows = tx.all::<ListReviewsPage>(params).await?;
                let next = next_page(&mut rows, size, |row| {
                    uuid_text(row.0).map(|review| review.to_string())
                })?;
                let reviews = rows.into_iter().map(review_view);
                Ok::<_, Fault>(ListReviewsResponse {
                    reviews: reviews.collect::<Result<_, _>>()?,
                    next_page_token: next,
                    as_of: core.clock.now(),
                })
            })
        })
        .await
    }

    pub(crate) async fn decide_review(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideReview>,
        request: &DecideReviewRequest,
    ) -> Result<DecideReviewResponse, Fault> {
        let (by, _) = asking(admitted)?;
        self.rules(tx).await?.fresh()?;
        standing(tx, &[by], None).await?;
        let row = row_of(&request.review_id, "review_id")?;
        let params = (row, staff_row(by), request.decision.code());
        answer(&said(tx.optional::<Decide>(params).await?)?)?;
        let found = tx.optional::<Review>((row,)).await?;
        let review = review_view(found.ok_or(Fault::Damaged)?)?;
        if request.decision == StaffReviewDecision::End {
            let text = format!("review\n{}\n{}", review.assignment_id, review.right);
            let event = StaffEvent::RightsChanged(StaffRightsChanged {
                person_id: Some(review.person_id),
                role_code: None,
                digest: digest_of(text.as_bytes())?,
            });
            tell(tx, review.person_id, event).await?;
        }
        Ok(DecideReviewResponse { review })
    }
}
