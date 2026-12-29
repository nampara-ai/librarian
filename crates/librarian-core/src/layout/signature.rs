//! What the digital signatures of a file say, and what holds of it.
//!
//! The check is arithmetic: whether the signed bytes are still those that were
//! signed, whether the signature fits the key in its certificate, and what the
//! file gained afterwards. It says nothing about who the signer is. For that a
//! list of trusted issuers and their revocations is needed, which is not read.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Signature,
    /// A time stamp for the whole file, set by a time stamp service.
    TimeStamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The signed bytes are unchanged and the signature fits its certificate.
    Intact,
    /// They are not, or it does not.
    Broken,
    /// Not checked; `note` says why.
    Unchecked,
}

/// What a certifying signature lets others change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Permits {
    Nothing,
    FormsAndSignatures,
    FormsSignaturesAndNotes,
}

/// A page that is not as it was when the signature was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Change {
    pub page: u32,
    /// The text of the page is another one. Without it only the look changed,
    /// as by a further signature, a stamp, a note or a filled field.
    pub text: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Signature {
    pub kind: Kind,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// As the certificate names them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    /// The time by the clock of the signer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed: Option<String>,
    /// The time by a time stamp service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamped: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permits: Option<Permits>,
    /// Bytes that were added to the file after this signature.
    pub added: u64,
    /// Pages changed since, up to the present state of the file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<Change>,
}

impl Signature {
    /// Who signed, for a sentence.
    pub fn name(&self) -> String {
        match (&self.signer, self.kind) {
            (Some(signer), _) => format!("the signature of {signer}"),
            (None, Kind::Signature) => "a signature".into(),
            (None, Kind::TimeStamp) => "the time stamp".into(),
        }
    }
}

/// Findings that a person must look at, with the page they concern. The
/// signatures are in the order in which they were made.
pub fn findings(signatures: &[Signature]) -> Vec<(u32, String)> {
    let mut found = Vec::new();
    for signature in signatures {
        if signature.state == State::Broken {
            let why = signature.note.as_deref().unwrap_or("it was changed");
            found.push((
                1,
                format!("{} does not hold: {why}", upper(signature.name())),
            ));
        }
    }
    let Some(last) = signatures.last() else {
        return found;
    };
    let mut told = Vec::new();
    for signature in signatures {
        for change in signature.changed.iter().filter(|change| change.text) {
            if !told.contains(&change.page) {
                told.push(change.page);
                let name = signature.name();
                found.push((
                    change.page,
                    format!("the text of this page was changed after {name}"),
                ));
            }
        }
    }
    for change in last.changed.iter().filter(|change| !change.text) {
        if !told.contains(&change.page) {
            let name = last.name();
            found.push((
                change.page,
                format!("something was added or changed on this page after {name}"),
            ));
        }
    }
    found
}

fn upper(text: String) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
