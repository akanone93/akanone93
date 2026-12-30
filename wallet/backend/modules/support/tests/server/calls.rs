// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The calls that the tests make.

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Caller, Refusal};
use kit_errors::GeneralError;
use serde_json::{Value, json};
use support::{SupportError, op};

use crate::world::{Result, World, cnv, hex, request, write};

pub(crate) fn general(error: GeneralError) -> Refusal<SupportError> {
    Refusal::from(error)
}

/// The refusal as text, to compare it: a refusal carries no value that could differ.
pub(crate) fn refused<T: core::fmt::Debug>(result: Result<T>, wanted: &Refusal<SupportError>) {
    let found = result.expect_err("an answer instead of a refusal");
    assert_eq!(format!("{found:?}"), format!("{wanted:?}"));
}

pub(crate) fn not_found<T: core::fmt::Debug>(result: Result<T>) {
    refused(result, &general(GeneralError::NotFound));
}

pub(crate) fn invalid<T: core::fmt::Debug>(result: Result<T>, field: &'static str) {
    refused(result, &general(GeneralError::InvalidRequest { field }));
}

pub(crate) fn own<T: core::fmt::Debug>(result: Result<T>, error: SupportError) {
    refused(result, &Refusal::Module(error));
}

impl World {
    pub(crate) async fn start(
        &self,
        who: (Caller, bool),
        key: u8,
        text: &str,
    ) -> Result<support::StartConversationResponse> {
        let request = request::<op::StartConversation>(&json!({
            "language": "en", "channel": "SUPPORT_CHANNEL_APP", "text": text,
        }));
        write!(
            self,
            StartConversation,
            start_conversation, who, key, request
        )
    }

    pub(crate) async fn send(
        &self,
        who: (Caller, bool),
        key: u8,
        conversation: &str,
        text: &str,
    ) -> Result<support::SendMessageResponse> {
        let request = request::<op::SendMessage>(&json!({
            "conversationId": conversation, "text": text,
        }));
        write!(self, SendMessage, send_message, who, key, request)
    }

    pub(crate) async fn solve(
        &self,
        who: (Caller, bool),
        key: u8,
        conversation: &str,
    ) -> Result<support::SolveConversationResponse> {
        let request = request::<op::SolveConversation>(&json!({ "conversationId": conversation }));
        write!(
            self,
            SolveConversation,
            solve_conversation, who, key, request
        )
    }

    pub(crate) async fn get(
        &self,
        who: (Caller, bool),
        conversation: &str,
    ) -> Result<support::GetConversationResponse> {
        let admitted = crate::world::admit::<op::GetConversation>(who, 90);
        let request = request::<op::GetConversation>(&json!({ "conversationId": conversation }));
        let mut context = self.context();
        support::SupportApi::get_conversation(&self.module, &mut context, &admitted, request).await
    }

    pub(crate) async fn list_of(
        &self,
        who: (Caller, bool),
        party: &str,
    ) -> Result<support::ListConversationsResponse> {
        let admitted = crate::world::admit::<op::ListConversations>(who, 91);
        let request = request::<op::ListConversations>(&json!({ "partyId": party }));
        let mut context = self.context();
        support::SupportApi::list_conversations(&self.module, &mut context, &admitted, request)
            .await
    }

    pub(crate) async fn reply(
        &self,
        who: (Caller, bool),
        key: u8,
        etag: &str,
        text: Option<&str>,
    ) -> Result<support::ReplyConversationResponse> {
        let mut body = json!({ "conversationId": cnv('1'), "etag": etag });
        if let Some(text) = text {
            body["text"] = Value::from(text);
        }
        let request = request::<op::ReplyConversation>(&body);
        write!(
            self,
            ReplyConversation,
            reply_conversation, who, key, request
        )
    }

    pub(crate) async fn hand_over(
        &self,
        key: u8,
        etag: &str,
        note: &str,
    ) -> Result<support::HandOverResponse> {
        let request = request::<op::HandOver>(&json!({
            "conversationId": cnv('1'), "etag": etag, "team": "cards", "note": note,
        }));
        write!(self, HandOver, hand_over, crate::world::CLERK, key, request)
    }

    /// One part of a file; the first names what the whole file is.
    pub(crate) async fn part(
        &self,
        key: u8,
        position: u32,
        content: &[u8],
        head: Option<(&str, &str, &[u8])>,
    ) -> Result<support::UploadFileResponse> {
        let mut part = json!({ "position": position, "content": base64(content) });
        if let Some((kind, media, whole)) = head {
            part["head"] = json!({
                "kind": kind, "mediaType": media, "sizeBytes": whole.len().to_string(),
                "sha256": hex(digest(&SHA256, whole).as_ref()),
            });
        }
        let request =
            request::<op::UploadFile>(&json!({ "conversationId": cnv('1'), "part": part }));
        let who = crate::world::CUSTOMER;
        write!(self, UploadFile, upload_file, who, key, request)
    }

    /// A whole JPEG in one part.
    pub(crate) async fn photo(&self, key: u8) -> Result<support::UploadFileResponse> {
        self.part(key, 0, &PHOTO, Some(("file", "image/jpeg", &PHOTO)))
            .await
    }
}

pub(crate) const PHOTO: [u8; 8] = [0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4];

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut three = [0_u8; 3];
        three[..chunk.len()].copy_from_slice(chunk);
        let n = u32::from(three[0]) << 16 | u32::from(three[1]) << 8 | u32::from(three[2]);
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}
