//! The structure tree of a tagged PDF, read through PDFium.
//!
//! The PDF engine's safe wrapper does not offer the structure tree. This crate
//! holds the few raw calls that read it. It opens the file a second time, and
//! only pages of files that declare themselves tagged are loaded again. The
//! signed byte ranges of a file are read here for the same reason.

use pdfium_render::prelude::{Pdfium, PdfiumLibraryBindings, PdfiumLibraryBindingsAccessor};
use std::{
    collections::HashMap,
    ffi::{c_int, c_uchar, c_ulong, c_void},
    fs::File,
    io::{Read, Seek, SeekFrom},
    ptr::null_mut,
};

const DEEPEST: usize = 64;
const MOST: usize = 100_000;

/// One element of the tree, after its parent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Node {
    /// Standard structure type, for example `P`, `H1`, `LI` or `TD`.
    pub kind: String,
    pub parent: Option<u32>,
    pub rowspan: u32,
    pub colspan: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// The element that holds the character.
    Node(u32),
    /// Marked by the author as page furniture.
    Artifact,
    None,
}

#[derive(Debug, Clone, Default)]
pub struct Sheet {
    pub nodes: Vec<Node>,
    /// One entry for each character, in the order of the engine's text page.
    pub chars: Vec<(char, Owner)>,
}

struct Raw;

impl PdfiumLibraryBindingsAccessor<'static> for Raw {}

#[repr(C)]
struct Access {
    length: c_ulong,
    block: unsafe extern "C" fn(*mut c_void, c_ulong, *mut c_uchar, c_ulong) -> c_int,
    file: *mut c_void,
}

unsafe extern "C" fn block(
    file: *mut c_void,
    at: c_ulong,
    to: *mut c_uchar,
    size: c_ulong,
) -> c_int {
    // SAFETY: `file` is the boxed file of a `Tagged`, which outlives the
    // document. PDFium gives a buffer of `size` bytes, which `fill` starts by
    // writing before it is read as a slice.
    let (file, buffer) = unsafe {
        to.write_bytes(0, size as usize);
        (
            &mut *file.cast::<File>(),
            std::slice::from_raw_parts_mut(to, size as usize),
        )
    };
    #[allow(clippy::unnecessary_cast)]
    let read = file
        .seek(SeekFrom::Start(at as u64))
        .and_then(|_| file.read_exact(buffer));
    c_int::from(read.is_ok())
}

pub struct Tagged {
    bindings: &'static dyn PdfiumLibraryBindings,
    document: *mut c_void,
    access: *mut Access,
}

impl Tagged {
    /// Open the file again when its catalog says that it is tagged.
    /// The engine must be bound, which the reference to it shows.
    pub fn open(_engine: &Pdfium, file: File) -> Option<Self> {
        let length = c_ulong::try_from(file.metadata().ok()?.len()).ok()?;
        let access = Box::into_raw(Box::new(Access {
            length,
            block,
            file: Box::into_raw(Box::new(file)).cast(),
        }));
        let bindings = Raw.bindings();
        // SAFETY: `access` has the layout of FPDF_FILEACCESS and lives until
        // the document is closed in `drop`.
        let document = unsafe { bindings.FPDF_LoadCustomDocument(access.cast(), None) };
        let opened = Self {
            bindings,
            document: document.cast(),
            access,
        };
        // SAFETY: the handle was checked and stays open while `opened` lives.
        let tagged = !document.is_null()
            && bindings.is_true(unsafe { bindings.FPDFCatalog_IsTagged(document) });
        tagged.then_some(opened)
    }

    /// Structure of one page, or nothing when the tree has no table for it.
    /// The characters are the costly part, and only tables are used so far.
    pub fn page(&self, index: u32) -> Option<Sheet> {
        let api = self.bindings;
        // SAFETY: every handle is checked before use, used only within this
        // call and closed in reverse order of opening.
        unsafe {
            let page = api.FPDF_LoadPage(self.document.cast(), index as c_int);
            if page.is_null() {
                return None;
            }
            let mut sheet = None;
            let tree = api.FPDF_StructTree_GetForPage(page);
            if !tree.is_null() {
                let mut nodes = Vec::new();
                let mut content = HashMap::new();
                for at in 0..api.FPDF_StructTree_CountChildren(tree) {
                    let root = api.FPDF_StructTree_GetChildAtIndex(tree, at);
                    self.collect(root.cast(), None, 0, &mut nodes, &mut content);
                }
                let tabled = nodes.iter().any(|node: &Node| node.kind == "Table");
                if tabled && !content.is_empty() {
                    let text = api.FPDFText_LoadPage(page);
                    if !text.is_null() {
                        let chars = self.owners(text.cast(), &content);
                        sheet = Some(Sheet { nodes, chars });
                        api.FPDFText_ClosePage(text);
                    }
                }
                api.FPDF_StructTree_Close(tree);
            }
            api.FPDF_ClosePage(page);
            sheet
        }
    }

    unsafe fn collect(
        &self,
        element: *mut c_void,
        parent: Option<u32>,
        depth: usize,
        nodes: &mut Vec<Node>,
        content: &mut HashMap<c_int, u32>,
    ) {
        if element.is_null() || depth > DEEPEST || nodes.len() >= MOST {
            return;
        }
        let api = self.bindings;
        let me = nodes.len() as u32;
        // SAFETY: the element belongs to the open tree of the caller.
        unsafe {
            let kind =
                wide(|buffer, size| api.FPDF_StructElement_GetType(element.cast(), buffer, size));
            let mut node = Node {
                kind,
                parent,
                rowspan: 1,
                colspan: 1,
            };
            if matches!(node.kind.as_str(), "TD" | "TH") {
                for at in 0..api.FPDF_StructElement_GetAttributeCount(element.cast()) {
                    let set = api.FPDF_StructElement_GetAttributeAtIndex(element.cast(), at);
                    for (name, span) in [
                        ("RowSpan", &mut node.rowspan),
                        ("ColSpan", &mut node.colspan),
                    ] {
                        let value = match set.is_null() {
                            true => continue,
                            false => api.FPDF_StructElement_Attr_GetValue(set, name),
                        };
                        let mut number = 0f32;
                        if !value.is_null()
                            && api.is_true(
                                api.FPDF_StructElement_Attr_GetNumberValue(value, &mut number),
                            )
                        {
                            *span = (number as u32).clamp(1, 1000);
                        }
                    }
                }
            }
            nodes.push(node);
            for at in 0..api.FPDF_StructElement_CountChildren(element.cast()) {
                let mark = api.FPDF_StructElement_GetChildMarkedContentID(element.cast(), at);
                if mark >= 0 {
                    content.entry(mark).or_insert(me);
                    continue;
                }
                let child = api.FPDF_StructElement_GetChildAtIndex(element.cast(), at);
                self.collect(child.cast(), Some(me), depth + 1, nodes, content);
            }
        }
    }

    unsafe fn owners(
        &self,
        text: *mut c_void,
        content: &HashMap<c_int, u32>,
    ) -> Vec<(char, Owner)> {
        let api = self.bindings;
        let mut known: HashMap<*mut c_void, Owner> = HashMap::new();
        // SAFETY: the text page is open, and objects live as long as the page.
        unsafe {
            (0..api.FPDFText_CountChars(text.cast()))
                .map(|at| {
                    let code = api.FPDFText_GetUnicode(text.cast(), at);
                    let object = api.FPDFText_GetTextObject(text.cast(), at);
                    let owner = match object.is_null() {
                        true => Owner::None,
                        false => *known.entry(object.cast()).or_insert_with(|| {
                            let mark = api.FPDFPageObj_GetMarkedContentID(object);
                            match content.get(&mark) {
                                Some(node) => Owner::Node(*node),
                                None if self.furniture(object.cast()) => Owner::Artifact,
                                None => Owner::None,
                            }
                        }),
                    };
                    (char::from_u32(code).unwrap_or('\0'), owner)
                })
                .collect()
        }
    }

    unsafe fn furniture(&self, object: *mut c_void) -> bool {
        let api = self.bindings;
        // SAFETY: the object belongs to the page that the caller holds open.
        unsafe {
            (0..api.FPDFPageObj_CountMarks(object.cast()).max(0)).any(|at| {
                let mark = api.FPDFPageObj_GetMark(object.cast(), at as c_ulong);
                !mark.is_null()
                    && wide(|buffer, size| {
                        let mut needed: c_ulong = 0;
                        api.FPDFPageObjMark_GetName(mark, buffer.cast(), size, &mut needed);
                        needed
                    }) == "Artifact"
            })
        }
    }
}

impl Drop for Tagged {
    fn drop(&mut self) {
        // SAFETY: both boxes were made in `open`, and nothing uses them once
        // the document is closed.
        unsafe {
            if !self.document.is_null() {
                self.bindings.FPDF_CloseDocument(self.document.cast());
            }
            let access = Box::from_raw(self.access);
            drop(Box::from_raw(access.file.cast::<File>()));
        }
    }
}

/// A digital signature as the file holds it.
#[derive(Debug, Clone, Default)]
pub struct Seal {
    /// Start and length of each piece of the file that it covers.
    pub ranges: Vec<i32>,
    /// The signed message.
    pub contents: Vec<u8>,
    /// Form of the message, for example `adbe.pkcs7.detached`.
    pub filter: String,
    /// Time of signing as written beside the message.
    pub time: String,
    /// Changes that a certifying signature permits, 1 to 3, or 0.
    pub permission: u32,
}

/// The whole file and the signatures on the first level of its form.
pub fn seals(_engine: &Pdfium, mut file: &File) -> Option<(Vec<u8>, Vec<Seal>)> {
    let mut data = Vec::new();
    file.rewind().ok()?;
    file.read_to_end(&mut data).ok()?;
    let api = Raw.bindings();
    // SAFETY: `data` outlives the document, which is closed below. A handle of
    // a signature is checked and used only while the document is open.
    let seals = unsafe {
        let document = api.FPDF_LoadMemDocument64(&data, None);
        if document.is_null() {
            return None;
        }
        let seals = (0..api.FPDF_GetSignatureCount(document).min(256))
            .map(|index| api.FPDF_GetSignatureObject(document, index))
            .filter(|signature| !signature.is_null())
            .map(|signature| Seal {
                ranges: {
                    let count = api.FPDFSignatureObj_GetByteRange(signature, null_mut(), 0);
                    let mut ranges = vec![0; count.min(1024) as usize];
                    let size = ranges.len() as c_ulong;
                    api.FPDFSignatureObj_GetByteRange(signature, ranges.as_mut_ptr(), size);
                    ranges
                },
                contents: bytes(|to, size| api.FPDFSignatureObj_GetContents(signature, to, size)),
                filter: ascii(|to, size| {
                    api.FPDFSignatureObj_GetSubFilter(signature, to.cast(), size)
                }),
                time: ascii(|to, size| api.FPDFSignatureObj_GetTime(signature, to.cast(), size)),
                permission: api.FPDFSignatureObj_GetDocMDPPermission(signature),
            })
            // A field that nobody has signed yet has no message.
            .filter(|seal| !seal.contents.is_empty())
            .collect::<Vec<_>>();
        api.FPDF_CloseDocument(document);
        seals
    };
    Some((data, seals))
}

/// Read bytes from a call that reports how many it has.
fn bytes(mut call: impl FnMut(*mut c_void, c_ulong) -> c_ulong) -> Vec<u8> {
    const MOST: c_ulong = 16 << 20;
    let needed = call(null_mut(), 0);
    if needed == 0 || needed > MOST {
        return Vec::new();
    }
    let mut buffer = vec![0u8; needed as usize];
    call(buffer.as_mut_ptr().cast(), needed);
    buffer
}

fn ascii(call: impl FnMut(*mut c_void, c_ulong) -> c_ulong) -> String {
    let mut buffer = bytes(call);
    buffer.retain(|byte| *byte != 0);
    String::from_utf8_lossy(&buffer).into_owned()
}

/// Read a UTF-16LE string from a call that reports the bytes it needs.
fn wide(mut call: impl FnMut(*mut c_void, c_ulong) -> c_ulong) -> String {
    let needed = call(null_mut(), 0) as usize;
    if !(4..=4096).contains(&needed) {
        return String::new();
    }
    let mut units = vec![0u16; needed.div_ceil(2)];
    call(units.as_mut_ptr().cast(), needed as c_ulong);
    let length = units.iter().position(|u| *u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..length])
}
