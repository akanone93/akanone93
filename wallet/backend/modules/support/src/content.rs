// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The type of a file, read from its content, and the length of a voice message.

use crate::{SupportAttachmentKind, SupportMediaType};

/// The type that the first bytes show; nothing for every other content.
pub(crate) fn media_of(content: &[u8]) -> Option<SupportMediaType> {
    if content.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(SupportMediaType::Jpeg)
    } else if content.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(SupportMediaType::Png)
    } else if content.starts_with(b"%PDF-") {
        Some(SupportMediaType::Pdf)
    } else if content.starts_with(b"OggS") && content.get(28..36) == Some(b"OpusHead") {
        Some(SupportMediaType::Ogg)
    } else {
        None
    }
}

/// The name of the media type as a sender writes it.
pub(crate) const fn named(media: SupportMediaType) -> &'static str {
    match media {
        SupportMediaType::Jpeg => "image/jpeg",
        SupportMediaType::Png => "image/png",
        SupportMediaType::Pdf => "application/pdf",
        SupportMediaType::Ogg => "audio/ogg",
    }
}

/// A voice message is Opus in Ogg; every other accepted type is a file.
pub(crate) const fn kind_of(media: SupportMediaType) -> SupportAttachmentKind {
    match media {
        SupportMediaType::Ogg => SupportAttachmentKind::Voice,
        _ => SupportAttachmentKind::File,
    }
}

/// Length of one Opus frame in units of 0.5 ms (RFC 6716 §3.1).
fn frame(config: u8) -> u64 {
    let of = |sizes: &[u64], at: u8| sizes.get(usize::from(at)).copied().unwrap_or(120);
    match config {
        0..=11 => of(&[20, 40, 80, 120], config % 4),
        12..=15 => of(&[20, 40], config % 2),
        _ => of(&[5, 10, 20, 40], config % 4),
    }
}

/// Length of one packet: its frame length times its number of frames.
fn packet(first: u8, second: Option<u8>) -> Option<u64> {
    let frames = match first & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => u64::from(second? & 0x3f),
    };
    frame(first >> 3).checked_mul(frames)
}

/// The length of an Ogg Opus stream in milliseconds, counted from its packets and not from
/// what a header claims; nothing if a page is broken.
pub(crate) fn opus_millis(content: &[u8]) -> Option<u64> {
    let (mut rest, mut packets, mut halves) = (content, 0_u64, 0_u64);
    let mut continued = false;
    while !rest.is_empty() {
        if !rest.starts_with(b"OggS") {
            return None;
        }
        let count = usize::from(*rest.get(26)?);
        let table = rest.get(27..27_usize.checked_add(count)?)?;
        let mut body = rest.get(27_usize.checked_add(count)?..)?;
        for size in table {
            let segment = body.get(..usize::from(*size))?;
            body = body.get(usize::from(*size)..)?;
            if !continued {
                // The first two packets describe the stream.
                if packets >= 2 {
                    let length = segment
                        .first()
                        .map_or(Some(0), |f| packet(*f, segment.get(1).copied()));
                    halves = halves.checked_add(length?)?;
                }
                packets = packets.checked_add(1)?;
            }
            continued = *size == 255;
        }
        rest = body;
    }
    (packets > 2).then_some(halves / 2)
}
