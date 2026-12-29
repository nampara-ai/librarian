//! The structure tree of a tagged PDF, and letters missing in the text layer, read
//! through PDFium.
//!
//! The PDF engine's safe wrapper does not offer the structure tree or the marks of the
//! page objects. This crate holds the few raw calls that read them. It opens the file a
//! second time. Only pages of files that declare themselves tagged are loaded again, and
//! pages for which the caller asks for missing letters. The signed byte ranges of a file
//! are read here for the same reason.

use pdfium_render::prelude::{Pdfium, PdfiumLibraryBindings, PdfiumLibraryBindingsAccessor};
use std::{
    collections::{HashMap, HashSet},
    ffi::{c_int, c_uchar, c_ulong, c_void},
    fs::File,
    io::{Read, Seek, SeekFrom},
    ptr::null_mut,
};

const DEEPEST: usize = 64;
const MOST: usize = 100_000;
/// PDFium's kinds of a text object and of a string.
const TEXT: c_int = 1;
const STRING: c_int = 3;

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

/// A letter that is drawn on the page and missing in its text layer. The positions are
/// those of the page, with the origin at the bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Omitted {
    pub text: char,
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
    pub origin: (f32, f32),
    pub size: f32,
    pub font: String,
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
    tagged: bool,
}

impl Tagged {
    /// Open the file again. The engine must be bound, which the reference to it shows.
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
        // SAFETY: the handle is checked, and stays open while the result lives.
        let tagged = !document.is_null()
            && bindings.is_true(unsafe { bindings.FPDFCatalog_IsTagged(document) });
        let opened = Self {
            bindings,
            document: document.cast(),
            access,
            tagged,
        };
        (!document.is_null()).then_some(opened)
    }

    /// Letters of a page that have a second text in the file and none in the text page.
    pub fn omitted(&self, index: u32) -> Vec<Omitted> {
        let api = self.bindings;
        // SAFETY: every handle is checked before use, used only within this
        // call and closed in reverse order of opening.
        unsafe {
            let page = api.FPDF_LoadPage(self.document.cast(), index as c_int);
            if page.is_null() {
                return Vec::new();
            }
            let mut read = HashSet::new();
            let text = api.FPDFText_LoadPage(page);
            if !text.is_null() {
                let count = api.FPDFText_CountChars(text);
                read.extend((0..count).map(|at| api.FPDFText_GetTextObject(text, at)));
                api.FPDFText_ClosePage(text);
            }
            // Objects under one mark share its text. It is lost when none of them has it.
            let mut groups: HashMap<_, Vec<_>> = HashMap::new();
            for at in 0..api.FPDFPage_CountObjects(page) {
                let object = api.FPDFPage_GetObject(page, at);
                if object.is_null() || api.FPDFPageObj_GetType(object) != TEXT {
                    continue;
                }
                for at in 0..api.FPDFPageObj_CountMarks(object).max(0) {
                    let mark = api.FPDFPageObj_GetMark(object, at as c_ulong);
                    if !mark.is_null()
                        && api.FPDFPageObjMark_GetParamValueType(mark, "ActualText") == STRING
                    {
                        groups.entry(mark).or_default().push(object);
                    }
                }
            }
            groups.retain(|_, objects| objects.iter().all(|object| !read.contains(object)));
            let mut lost = HashSet::new();
            for (mark, objects) in groups {
                for object in objects {
                    api.FPDFPageObj_RemoveMark(object, mark);
                    lost.insert(object);
                }
            }
            let mut letters = Vec::new();
            let text = match lost.is_empty() {
                true => null_mut(),
                false => api.FPDFText_LoadPage(page),
            };
            if !text.is_null() {
                let own = |at: &c_int| lost.contains(&api.FPDFText_GetTextObject(text, *at));
                let places: Vec<c_int> = (0..api.FPDFText_CountChars(text)).filter(own).collect();
                letters = self.letters(text.cast(), &places);
                api.FPDFText_ClosePage(text);
            }
            api.FPDF_ClosePage(page);
            letters
        }
    }

    unsafe fn letters(&self, text: *mut c_void, places: &[c_int]) -> Vec<Omitted> {
        let api = self.bindings;
        let mut letters: Vec<Omitted> = Vec::new();
        let mut high = None;
        for &at in places {
            // SAFETY: the text page is open, and the places are those of its characters.
            let (code, letter) = unsafe {
                let [mut left, mut right, mut bottom, mut top] = [0f64; 4];
                let (mut x, mut y) = (0f64, 0f64);
                // Its fields a to f, in the order of FS_MATRIX.
                let mut matrix = [0f32; 6];
                let text = text.cast();
                let known = api.is_true(api.FPDFText_GetCharBox(
                    text,
                    at,
                    &mut left,
                    &mut right,
                    &mut bottom,
                    &mut top,
                )) && api.is_true(api.FPDFText_GetCharOrigin(text, at, &mut x, &mut y))
                    && api.is_true(api.FPDFText_GetMatrix(text, at, (&raw mut matrix).cast()));
                let [a, b, c, d, ..] = matrix;
                if !known || right <= left || top <= bottom || b.abs() > 1e-3 * a {
                    continue;
                }
                let mut name = vec![0u8; 256];
                let used = api.FPDFText_GetFontInfo(
                    text,
                    at,
                    name.as_mut_ptr().cast(),
                    name.len() as c_ulong,
                    null_mut(),
                );
                name.truncate((used as usize).clamp(1, 256) - 1);
                let letter = Omitted {
                    text: char::REPLACEMENT_CHARACTER,
                    left: left as f32,
                    bottom: bottom as f32,
                    right: right as f32,
                    top: top as f32,
                    origin: (x as f32, y as f32),
                    size: api.FPDFText_GetFontSize(text, at) as f32 * c.hypot(d),
                    font: String::from_utf8_lossy(&name).into_owned(),
                };
                (api.FPDFText_GetUnicode(text, at), letter)
            };
            // One letter can come as two units, and as the same two again.
            let text = match (high.take(), code) {
                (_, 0xd800..=0xdbff) => {
                    high = Some(code);
                    continue;
                }
                (Some(high), 0xdc00..=0xdfff) => {
                    char::from_u32(0x10000 + ((high - 0xd800) << 10) + (code - 0xdc00))
                }
                _ => char::from_u32(code),
            };
            let letter = Omitted {
                text: text.unwrap_or(char::REPLACEMENT_CHARACTER),
                ..letter
            };
            if !letter.text.is_whitespace() && letters.last() != Some(&letter) {
                letters.push(letter);
            }
        }
        letters
    }

    /// Structure of one page, or nothing when the tree has no table for it.
    /// The characters are the costly part, and only tables are used so far.
    pub fn page(&self, index: u32) -> Option<Sheet> {
        if !self.tagged {
            return None;
        }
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
