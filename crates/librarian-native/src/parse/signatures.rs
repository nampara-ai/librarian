//! The digital signatures of a PDF: read, checked and compared with the file.
//!
//! PDFium lists the signatures and the byte ranges they cover. This module
//! reads the signed message (CMS, RFC 5652), recomputes the digest of the
//! ranges, checks the signature with the key of the signer's certificate and
//! compares the pages at the time of signing with the pages of today. Identity
//! numbers and addresses in the certificate are not taken over.

use aws_lc_rs::{digest, signature as keys};
use librarian_core::layout::signature::{Change, Kind, Permits, Signature, State};
use librarian_tags::Seal;
use pdfium_render::prelude::*;

/// Pages drawn for the comparison, over all signatures of a file.
const MOST_DRAWN: usize = 1_200;

mod oid {
    pub const SIGNED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 7, 2];
    pub const DIGEST: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 9, 4];
    pub const TIME: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 9, 5];
    pub const STAMP: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 9, 16, 2, 14];
    pub const RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1];
    pub const EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1];
    pub const SHA1: &[u8] = &[0x2b, 0x0e, 3, 2, 26];
    pub const SHA2: &[u8] = &[0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2];
    pub const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 3, 1, 7];
    pub const P384: &[u8] = &[0x2b, 0x81, 4, 0, 34];
    pub const P521: &[u8] = &[0x2b, 0x81, 4, 0, 35];
    pub const NAME: &[u8] = &[0x55, 4, 3];
    pub const ORGANIZATION: &[u8] = &[0x55, 4, 10];
}

/// One value of the ASN.1 encoding. Both the definite and the indefinite form
/// of a length occur in signed files.
#[derive(Clone, Copy)]
struct Item<'a> {
    tag: u8,
    body: &'a [u8],
    whole: &'a [u8],
}

fn item(data: &[u8], depth: usize) -> Option<(Item<'_>, &[u8])> {
    let (&tag, rest) = data.split_first()?;
    let (&first, mut rest) = rest.split_first()?;
    if depth > 24 || tag & 0x1f == 0x1f {
        return None;
    }
    let length = match first {
        0..=0x7f => first as usize,
        0x80 if tag & 0x20 != 0 => {
            let mut left = rest;
            while !left.starts_with(&[0, 0]) {
                left = item(left, depth + 1)?.1;
            }
            let body = &rest[..rest.len() - left.len()];
            let whole = &data[..data.len() - left.len() + 2];
            return Some((Item { tag, body, whole }, &left[2..]));
        }
        0x81..=0x84 => {
            let (size, after) = rest.split_at_checked(first as usize & 0x7f)?;
            rest = after;
            size.iter().fold(0, |sum, byte| sum << 8 | *byte as usize)
        }
        _ => return None,
    };
    let (body, after) = rest.split_at_checked(length)?;
    let whole = &data[..data.len() - after.len()];
    Some((Item { tag, body, whole }, after))
}

impl<'a> Item<'a> {
    fn parts(&self) -> Vec<Item<'a>> {
        let mut left = self.body;
        std::iter::from_fn(|| {
            let (part, rest) = item(left, 0)?;
            left = rest;
            Some(part)
        })
        .collect()
    }

    /// Octets, which may come in pieces.
    fn octets(&self) -> Vec<u8> {
        match self.tag & 0x20 {
            0 => self.body.to_vec(),
            _ => self.parts().iter().flat_map(Item::octets).collect(),
        }
    }

    fn text(&self) -> Option<String> {
        let text = match self.tag {
            0x0c | 0x13 | 0x16 => String::from_utf8_lossy(self.body).into_owned(),
            0x14 => self.body.iter().map(|byte| *byte as char).collect(),
            0x1e => {
                let units = self.body.as_chunks::<2>().0.iter();
                let units: Vec<u16> = units.map(|pair| u16::from_be_bytes(*pair)).collect();
                String::from_utf16_lossy(&units)
            }
            _ => return None,
        };
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty()).then_some(text)
    }

    /// `UTCTime` or `GeneralizedTime` in universal time.
    fn time(&self) -> Option<String> {
        let text = std::str::from_utf8(self.body).ok()?;
        let text = match self.tag {
            0x17 if text < "50" => format!("20{text}"),
            0x17 => format!("19{text}"),
            0x18 => text.into(),
            _ => return None,
        };
        text.ends_with('Z').then(|| clock(&text, "Z"))?
    }
}

/// `20210504113208` and a zone as `2021-05-04T11:32:08` and the zone.
fn clock(digits: &str, zone: &str) -> Option<String> {
    let digits = digits.get(..14)?;
    digits.bytes().all(|byte| byte.is_ascii_digit()).then(|| {
        let part = |from: usize| &digits[from..from + 2];
        let (month, day) = (part(4), part(6));
        let (hour, minute, second) = (part(8), part(10), part(12));
        let year = &digits[..4];
        format!("{year}-{month}-{day}T{hour}:{minute}:{second}{zone}")
    })
}

/// The time in the signature's own entry: `D:20210504133208+02'00'`.
fn entry_time(text: &str) -> Option<String> {
    let text = text.trim_start_matches("D:");
    let zone: String = text.get(14..)?.chars().filter(|c| *c != '\'').collect();
    let zone = match zone.as_bytes() {
        [] => String::new(),
        [b'Z', ..] => "Z".into(),
        [b'+' | b'-', rest @ ..] if rest.len() == 4 && rest.is_ascii() => {
            format!("{}:{}", &zone[..3], &zone[3..])
        }
        _ => return None,
    };
    clock(text, &zone)
}

fn hash(method: &[u8]) -> Option<&'static digest::Algorithm> {
    if method == oid::SHA1 {
        return Some(&digest::SHA1_FOR_LEGACY_USE_ONLY);
    }
    match method.strip_prefix(oid::SHA2)? {
        [1] => Some(&digest::SHA256),
        [2] => Some(&digest::SHA384),
        [3] => Some(&digest::SHA512),
        _ => None,
    }
}

fn digest_of(method: &'static digest::Algorithm, pieces: &[&[u8]]) -> Vec<u8> {
    let mut context = digest::Context::new(method);
    pieces.iter().for_each(|piece| context.update(piece));
    context.finish().as_ref().to_vec()
}

struct Certificate<'a> {
    whole: &'a [u8],
    serial: &'a [u8],
    issuer: Item<'a>,
    subject: Item<'a>,
    key: Item<'a>,
}

fn certificate(whole: Item<'_>) -> Option<Certificate<'_>> {
    let body = whole.parts().first()?.parts();
    let from = usize::from(body.first()?.tag == 0xa0);
    Some(Certificate {
        whole: whole.whole,
        serial: body.get(from)?.body,
        issuer: *body.get(from + 2)?,
        subject: *body.get(from + 4)?,
        key: *body.get(from + 5)?,
    })
}

fn named(name: Item<'_>, wanted: &[u8]) -> Option<String> {
    name.parts().iter().flat_map(Item::parts).find_map(|pair| {
        let pair = pair.parts();
        (pair.first()?.body == wanted).then(|| pair.get(1)?.text())?
    })
}

/// The signed message, taken apart.
struct Message<'a> {
    content: Option<Vec<u8>>,
    certificate: Option<Certificate<'a>>,
    digest: &'a [u8],
    /// The attributes that the signature covers, as they are signed.
    attributes: Option<Vec<u8>>,
    stated: Option<Vec<u8>>,
    time: Option<String>,
    method: &'a [u8],
    signature: Vec<u8>,
    stamp: Option<&'a [u8]>,
}

fn attribute<'a>(attributes: &[Item<'a>], wanted: &[u8]) -> Option<Item<'a>> {
    attributes.iter().find_map(|attribute| {
        let parts = attribute.parts();
        (parts.first()?.body == wanted).then(|| parts.get(1)?.parts().first().copied())?
    })
}

fn message(data: &[u8]) -> Option<Message<'_>> {
    let outer = item(data, 0)?.0.parts();
    if outer.first()?.body != oid::SIGNED_DATA {
        return None;
    }
    let signed = outer.get(1)?.parts().first()?.parts();
    let content = signed.get(2)?.parts();
    let content = content
        .get(1)
        .and_then(|c| Some(c.parts().first()?.octets()));
    let certificates = signed.iter().skip(3).find(|part| part.tag == 0xa0);
    let certificates = certificates.map_or(Vec::new(), Item::parts);
    let signer = signed.iter().skip(3).find(|part| part.tag == 0x31)?;
    let signer = signer.parts().first()?.parts();
    let who = signer.get(1)?;
    let mut rest = signer[2..].iter();
    let digest = rest.next()?.parts().first()?.body;
    let mut next = rest.next()?;
    let covered = (next.tag == 0xa0).then_some(*next);
    if covered.is_some() {
        next = rest.next()?;
    }
    let method = next.parts().first()?.body;
    let signature = rest.next()?.octets();
    let loose = rest.next().filter(|part| part.tag == 0xa1);
    let loose = loose.map_or(Vec::new(), Item::parts);
    let inner = covered.map_or(Vec::new(), |covered| covered.parts());
    let certificate =
        certificates
            .into_iter()
            .filter_map(certificate)
            .find(|certificate| match who.tag {
                0x30 => {
                    let parts = who.parts();
                    parts
                        .first()
                        .is_some_and(|p| p.whole == certificate.issuer.whole)
                        && parts.get(1).is_some_and(|p| p.body == certificate.serial)
                }
                // The other way to name it is the mark of its key.
                _ => {
                    let mark = who.octets();
                    !mark.is_empty() && certificate.whole.windows(mark.len()).any(|w| w == mark)
                }
            });
    Some(Message {
        content,
        certificate,
        digest,
        // They are signed as a set, but written with another tag.
        attributes: covered.map(|covered| [&[0x31], &covered.whole[1..]].concat()),
        stated: attribute(&inner, oid::DIGEST).map(|value| value.octets()),
        time: attribute(&inner, oid::TIME).and_then(|value| value.time()),
        method,
        signature,
        stamp: attribute(&loose, oid::STAMP).map(|value| value.whole),
    })
}

/// Why a signature does not hold, or why that cannot be said.
enum Doubt {
    Broken(&'static str),
    Unchecked(&'static str),
}

/// Check the signature with the key of the certificate over `signed`.
fn fits(message: &Message<'_>, signed: &[u8]) -> Result<(), Doubt> {
    use Doubt::{Broken, Unchecked};
    let certificate = message.certificate.as_ref();
    let certificate = certificate.ok_or(Unchecked("the file does not hold the certificate"))?;
    let unknown = Unchecked("the kind of key is not supported");
    let parts = certificate.key.parts();
    let [kind, key, ..] = parts.as_slice() else {
        return Err(unknown);
    };
    let kind = kind.parts();
    let (Some(kind), curve) = (kind.first(), kind.get(1)) else {
        return Err(unknown);
    };
    let Some(key) = key.body.get(1..) else {
        return Err(unknown);
    };
    let size = hash(message.digest).map(|method| method.output_len());
    let pss = message.method.strip_prefix(oid::RSA) == Some(&[10]);
    let way: &'static dyn keys::VerificationAlgorithm = match kind.body.strip_prefix(oid::RSA) {
        Some(_) => match (pss, size) {
            (true, Some(32)) => &keys::RSA_PSS_2048_8192_SHA256,
            (true, Some(48)) => &keys::RSA_PSS_2048_8192_SHA384,
            (true, Some(64)) => &keys::RSA_PSS_2048_8192_SHA512,
            (false, Some(20)) => &keys::RSA_PKCS1_1024_8192_SHA1_FOR_LEGACY_USE_ONLY,
            (false, Some(32)) => &keys::RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY,
            (false, Some(48)) => &keys::RSA_PKCS1_2048_8192_SHA384,
            (false, Some(64)) => &keys::RSA_PKCS1_1024_8192_SHA512_FOR_LEGACY_USE_ONLY,
            _ => return Err(unknown),
        },
        None if kind.body == oid::EC => match (curve.map(|c| c.body), size) {
            (Some(oid::P256), Some(20)) => &keys::ECDSA_P256_SHA1_ASN1,
            (Some(oid::P256), Some(32)) => &keys::ECDSA_P256_SHA256_ASN1,
            (Some(oid::P256), Some(48)) => &keys::ECDSA_P256_SHA384_ASN1,
            (Some(oid::P256), Some(64)) => &keys::ECDSA_P256_SHA512_ASN1,
            (Some(oid::P384), Some(32)) => &keys::ECDSA_P384_SHA256_ASN1,
            (Some(oid::P384), Some(48)) => &keys::ECDSA_P384_SHA384_ASN1,
            (Some(oid::P384), Some(64)) => &keys::ECDSA_P384_SHA512_ASN1,
            (Some(oid::P521), Some(32)) => &keys::ECDSA_P521_SHA256_ASN1,
            (Some(oid::P521), Some(48)) => &keys::ECDSA_P521_SHA384_ASN1,
            (Some(oid::P521), Some(64)) => &keys::ECDSA_P521_SHA512_ASN1,
            _ => return Err(unknown),
        },
        None => return Err(unknown),
    };
    keys::UnparsedPublicKey::new(way, key)
        .verify(signed, &message.signature)
        .map_err(|_| Broken("it does not fit the key of its certificate"))
}

/// Check a message whose content is `pieces`, or the digest of them.
fn holds(message: &Message<'_>, pieces: &[&[u8]], filter: &str) -> Result<(), Doubt> {
    use Doubt::{Broken, Unchecked};
    let changed = Broken("the signed part of the file was changed");
    let method = hash(message.digest).ok_or(Unchecked("the digest method is not supported"))?;
    let whole;
    let pieces = match &message.content {
        Some(content) if filter == "adbe.pkcs7.sha1" => {
            if *content != digest_of(&digest::SHA1_FOR_LEGACY_USE_ONLY, pieces) {
                return Err(changed);
            }
            whole = [content.as_slice()];
            &whole
        }
        _ => pieces,
    };
    match (&message.attributes, &message.stated) {
        (Some(attributes), Some(stated)) => {
            if *stated != digest_of(method, pieces) {
                return Err(changed);
            }
            fits(message, attributes)
        }
        (Some(_), None) => Err(Unchecked("it does not state a digest")),
        (None, _) => fits(message, &pieces.concat()),
    }
}

/// The time that a time stamp states for `pieces`, when it holds.
fn stamped(message: &Message<'_>, pieces: &[&[u8]]) -> Result<String, Doubt> {
    use Doubt::{Broken, Unchecked};
    let read = || {
        let content = message.content.as_deref()?;
        let parts = item(content, 0)?.0.parts();
        let imprint = parts.get(2)?.parts();
        let method = imprint.first()?.parts().first()?.body.to_vec();
        Some((
            content,
            method,
            imprint.get(1)?.octets(),
            parts.get(4)?.time()?,
        ))
    };
    let (content, method, imprint, time) =
        read().ok_or(Unchecked("the time stamp cannot be read"))?;
    let method = hash(&method).ok_or(Unchecked("the digest method is not supported"))?;
    if imprint != digest_of(method, pieces) {
        return Err(Broken("the stamped part of the file was changed"));
    }
    holds(message, &[content], "").map(|()| time)
}

/// The two pieces of the file that a signature covers. Between them there may
/// be nothing but the signature itself.
fn pieces<'a>(data: &'a [u8], ranges: &[i32]) -> Result<([&'a [u8]; 2], usize), Doubt> {
    let odd = Doubt::Unchecked("the byte ranges that it covers are not usual");
    let numbers: Option<Vec<usize>> = ranges.iter().map(|n| usize::try_from(*n).ok()).collect();
    let Some([0, first, from, length]) = numbers.as_deref() else {
        return Err(odd);
    };
    let Some(end) = from.checked_add(*length).filter(|_| first < from) else {
        return Err(odd);
    };
    if end > data.len() {
        return Err(Doubt::Broken("a part of the signed file is missing"));
    }
    let gap = &data[*first..*from];
    let alone = gap.first() == Some(&b'<')
        && gap.last() == Some(&b'>')
        && gap[1..gap.len() - 1]
            .iter()
            .all(|byte| byte.is_ascii_hexdigit() || byte.is_ascii_whitespace());
    match alone {
        true => Ok(([&data[..*first], &data[*from..end]], end)),
        false => Err(Doubt::Broken(
            "the part of the file that it leaves out holds more than the signature",
        )),
    }
}

fn read(seal: &Seal, data: &[u8]) -> (Signature, Option<usize>) {
    let mut signature = Signature {
        kind: match seal.filter.as_str() {
            "ETSI.RFC3161" => Kind::TimeStamp,
            _ => Kind::Signature,
        },
        state: State::Unchecked,
        note: None,
        signer: None,
        organization: None,
        issuer: None,
        signed: entry_time(&seal.time),
        stamped: None,
        permits: match seal.permission {
            1 => Some(Permits::Nothing),
            2 => Some(Permits::FormsAndSignatures),
            3 => Some(Permits::FormsSignaturesAndNotes),
            _ => None,
        },
        added: 0,
        changed: Vec::new(),
    };
    let message = message(&seal.contents);
    if let Some(message) = &message {
        if let Some(certificate) = &message.certificate {
            signature.signer = named(certificate.subject, oid::NAME);
            signature.organization = named(certificate.subject, oid::ORGANIZATION);
            signature.issuer = named(certificate.issuer, oid::NAME)
                .or_else(|| named(certificate.issuer, oid::ORGANIZATION));
        }
        signature.signed = message.time.clone().or(signature.signed);
    }
    let mut end = None;
    let result = pieces(data, &seal.ranges).and_then(|(pieces, until)| {
        end = Some(until);
        let message = message.as_ref();
        let message = message.ok_or(Doubt::Unchecked("its form is not supported"))?;
        if signature.kind == Kind::TimeStamp {
            signature.signed = None;
            signature.stamped = Some(stamped(message, &pieces)?);
            return Ok(());
        }
        holds(message, &pieces, &seal.filter)?;
        let stamp = message.stamp.and_then(self::message);
        signature.stamped = stamp.and_then(|stamp| stamped(&stamp, &[&message.signature]).ok());
        Ok(())
    });
    (signature.state, signature.note) = match result {
        Ok(()) => (State::Intact, None),
        Err(Doubt::Broken(why)) => (State::Broken, Some(why.into())),
        Err(Doubt::Unchecked(why)) => (State::Unchecked, Some(why.into())),
    };
    signature.added = end.map_or(0, |end| (data.len() - end) as u64);
    (signature, end)
}

/// Text and look of a page. The look is drawn small: enough to see a changed
/// digit, not enough to cost time.
struct Seen {
    text: String,
    look: Option<Vec<u8>>,
}

fn seen(page: &PdfPage<'_>, draw: bool) -> Seen {
    let config = PdfRenderConfig::new()
        .set_target_width(560)
        .set_maximum_height(1600);
    Seen {
        text: page.text().map(|text| text.all()).unwrap_or_default(),
        look: draw
            .then(|| page.render_with_config(&config).ok())
            .flatten()
            .map(|bitmap| bitmap.as_raw_bytes()),
    }
}

/// Pages of `new` that are not as in `old`, with the budget of drawn pages.
fn compared(old: &PdfDocument<'_>, new: &PdfDocument<'_>, budget: &mut usize) -> Vec<Change> {
    let (before, after) = (old.pages().len(), new.pages().len());
    let mut changes = Vec::new();
    for index in 0..before.max(after) {
        let page = index as u32 + 1;
        let (Ok(was), Ok(is)) = (old.pages().get(index), new.pages().get(index)) else {
            changes.push(Change {
                page: page.min(after as u32),
                text: true,
            });
            break;
        };
        let draw = *budget >= 2;
        *budget -= 2 * usize::from(draw);
        let (was, is) = (seen(&was, draw), seen(&is, draw));
        let text = was.text != is.text;
        if text || was.look != is.look {
            changes.push(Change { page, text });
        }
    }
    changes
}

/// Signatures that PDFium does not list, because it looks only at the first
/// level of the form. Their byte ranges stand in the file as plain text, or
/// nobody could have signed it. Usage rights, which Adobe signs, are left out.
fn unlisted(data: &[u8], listed: &[Seal]) -> Vec<Seal> {
    let mut found: Vec<Seal> = Vec::new();
    let marks = data.iter().enumerate().filter(|(_, byte)| **byte == b'/');
    for (at, _) in marks {
        let Some(rest) = data[at..].strip_prefix(b"/ByteRange") else {
            continue;
        };
        let rest = &rest[..rest.len().min(200)];
        let numbers = rest.split(|byte| *byte == b']').next().unwrap_or_default();
        let numbers = numbers.split(|byte| !byte.is_ascii_digit());
        let ranges: Vec<i32> = numbers
            .filter_map(|number| std::str::from_utf8(number).ok()?.parse().ok())
            .collect();
        let [0, first, from, _] = ranges[..] else {
            continue;
        };
        let (first, from) = (first as usize, from as usize);
        let known = |seal: &Seal| seal.ranges == ranges;
        if first >= from || from > data.len() || listed.iter().chain(&found).any(known) {
            continue;
        }
        // The object in which the mark stands. The message in it is one long
        // row of hexadecimal digits and does not disturb.
        let head = data[..at].windows(4).rposition(|word| word == b" obj");
        let end = data[at..].windows(6).position(|word| word == b"endobj");
        let end = at + end.unwrap_or(data.len() - at);
        let object = String::from_utf8_lossy(&data[head.unwrap_or(0)..end]);
        let after = |name: &str| object.split_once(name).map(|(_, rest)| rest.trim_start());
        let rights = |method: &str| method.starts_with("/UR");
        if after("/TransformMethod").is_some_and(rights) || object.contains("/Perms") {
            continue;
        }
        let filter = after("/SubFilter").and_then(|rest| {
            let name = rest.strip_prefix('/')?;
            name.split(|c: char| !c.is_alphanumeric() && c != '.')
                .next()
        });
        let hex: Vec<u8> = data[first..from]
            .iter()
            .filter_map(|byte| (*byte as char).to_digit(16))
            .map(|digit| digit as u8)
            .collect();
        found.push(Seal {
            contents: hex
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[a, b]| a << 4 | b)
                .collect(),
            filter: filter.unwrap_or_default().into(),
            time: after("/M")
                .and_then(|rest| rest.strip_prefix('(')?.split(')').next())
                .unwrap_or_default()
                .into(),
            permission: 0,
            ranges,
        });
    }
    found
}

/// All signatures, in the order in which the file grew. The file is opened
/// anew, because the reader of the pages takes notes and fields off them.
pub(super) fn check(pdfium: &Pdfium, file: &std::fs::File) -> Vec<Signature> {
    let Some((data, mut seals)) = librarian_tags::seals(pdfium, file) else {
        return Vec::new();
    };
    seals.extend(unlisted(&data, &seals));
    let mut found: Vec<_> = seals.iter().map(|seal| read(seal, &data)).collect();
    found.sort_by_key(|(_, end)| end.unwrap_or(usize::MAX));
    let mut budget = MOST_DRAWN;
    // From the last signature back, so that each comparison is of two
    // neighbouring states and each change is found once.
    let mut later = pdfium.load_pdf_from_byte_slice(&data, None).ok();
    let mut until = data.len();
    let mut changed: Vec<Change> = Vec::new();
    for (signature, end) in found.iter_mut().rev() {
        let Some(end) = *end else { continue };
        if end < until
            && let Some(state) = &later
            && let Ok(earlier) = pdfium.load_pdf_from_byte_slice(&data[..end], None)
        {
            for change in compared(&earlier, state, &mut budget) {
                match changed.iter_mut().find(|known| known.page == change.page) {
                    Some(known) => known.text |= change.text,
                    None => changed.push(change),
                }
            }
            changed.sort_by_key(|change| change.page);
            later = Some(earlier);
            until = end;
        }
        signature.changed = changed.clone();
    }
    found.into_iter().map(|(signature, _)| signature).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture is made by `tools/bench/signed_pdf.py`.
    const FILE: &[u8] = include_bytes!("signed.pdf");

    fn at(text: &[u8]) -> usize {
        let found = FILE.windows(text.len()).position(|window| window == text);
        found.unwrap()
    }

    fn seal() -> Seal {
        let start = at(b"/ByteRange[") + 11;
        let ranges = std::str::from_utf8(&FILE[start..start + 34]).unwrap();
        let ranges = ranges.split(['[', ']', ' ']).filter_map(|n| n.parse().ok());
        let ranges: Vec<i32> = ranges.take(4).collect();
        let hex = &FILE[ranges[1] as usize + 1..ranges[2] as usize - 1];
        let hex = std::str::from_utf8(hex).unwrap();
        let bytes = (0..hex.len()).step_by(2);
        Seal {
            ranges,
            contents: bytes
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect(),
            filter: "adbe.pkcs7.detached".into(),
            ..Seal::default()
        }
    }

    #[test]
    fn a_signature_holds_only_for_the_bytes_that_were_signed() {
        let (good, end) = read(&seal(), FILE);
        assert_eq!(
            (good.state, good.added),
            (State::Intact, 0),
            "{:?}",
            good.note
        );
        assert_eq!(good.signer.as_deref(), Some("Test Signer"));
        assert_eq!(end, Some(FILE.len()));
        assert!(good.signed.is_some());

        let mut rent = FILE.to_vec();
        rent[at(b"1,250.00")] = b'2';
        assert_eq!(read(&seal(), &rent).0.state, State::Broken);

        // A signature copied from elsewhere, with the digest made to match,
        // does not fit the key.
        let mut other = seal();
        let last = other.contents.iter().rposition(|byte| *byte != 0).unwrap();
        other.contents[last] ^= 1;
        assert_eq!(read(&other, FILE).0.state, State::Broken);

        // Something hidden beside the signature is not covered by it.
        let mut hidden = FILE.to_vec();
        let gap = seal().ranges[2] as usize;
        hidden[gap - 40..gap - 20].copy_from_slice(b"> /Rent (2,250.00) <");
        assert_eq!(read(&seal(), &hidden).0.state, State::Broken);

        let mut longer = FILE.to_vec();
        longer.extend_from_slice(b"\n% more\n");
        let listed = [seal()];
        let bare = unlisted(FILE, &[]);
        assert_eq!(
            (bare[0].ranges.clone(), &bare[0].filter),
            (seal().ranges, &listed[0].filter)
        );
        assert_eq!(read(&bare[0], FILE).0.state, State::Intact);
        assert!(unlisted(FILE, &listed).is_empty());
        let (kept, _) = read(&seal(), &longer);
        assert_eq!((kept.state, kept.added), (State::Intact, 8));
    }
}
