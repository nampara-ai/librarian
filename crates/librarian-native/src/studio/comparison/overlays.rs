//! Compare field values separately from annotation metadata. Raw names,
//! values, links, authors and comment text never leave this module.
use super::*;
use librarian_core::layout::MAX_OVERLAY_ITEMS;
use std::collections::BTreeMap;

#[derive(Debug, Serialize, JsonSchema)]
pub struct Address {
    pub page: u32,
    /// Index in the original page's PDFium annotation array.
    pub index: usize,
    pub kind: String,
    pub bbox: Option<Rect>,
    pub hidden: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Difference {
    pub left: Option<Address>,
    pub right: Option<Address>,
    /// For buttons this compares the individual widget's appearance state.
    pub value_changed: Option<bool>,
    /// The shared field selection may change while this widget stays off.
    pub group_value_changed: Option<bool>,
    pub attributes_changed: Option<bool>,
    pub uncertain: bool,
}

#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct Survey {
    pub left_items: usize,
    pub right_items: usize,
    pub left_incomplete_pages: Vec<u32>,
    pub right_incomplete_pages: Vec<u32>,
    /// Unsupported or unreadable values. These are coverage gaps even
    /// when matching field or annotation attributes did not change.
    pub left_unreadable_values: usize,
    pub right_unreadable_values: usize,
    /// Stable attributes, neither value readable. Counted outside differences.
    pub unverified_pairs: usize,
    pub omitted: usize,
    pub differences: Vec<Difference>,
}

#[derive(PartialEq, Eq)]
enum Value {
    Text(Option<String>),
    Button {
        state: String,
        group: Option<String>,
    },
    Choice(Option<String>, Vec<usize>),
    Comment(Option<String>),
    Uri(String),
    Destination(PdfPageIndex),
}

struct Item {
    at: Address,
    name: Option<String>,
    author: Option<String>,
    value: Option<Value>,
    locked: bool,
    read_only: bool,
}

#[derive(Default)]
pub(super) struct Items {
    list: Vec<Item>,
    incomplete: Option<u32>,
}
#[derive(Default)]
pub(super) struct Collection {
    pub forms: Items,
    pub notes: Items,
}

// PDF buttons can use any export name for the selected state (including
// "1"). A Yes-only interpretation misses these marks. Compare each widget's
// /AS independently from the potentially shared field value. Neither name
// is serialized. Missing appearance evidence is a coverage gap.
fn button(state: Option<String>, group: Option<String>) -> Option<Value> {
    let state = state.filter(|s| !s.is_empty())?;
    Some(Value::Button { state, group })
}

fn compare_values(left: Option<&Value>, right: Option<&Value>) -> (Option<bool>, Option<bool>) {
    match (left, right) {
        (
            Some(Value::Button { state: a, group: l }),
            Some(Value::Button { state: b, group: r }),
        ) => (Some(a != b), Some(l != r)),
        (Some(a), Some(b)) => (Some(a != b), None),
        _ => (None, None),
    }
}

fn field_value(f: &PdfFormField<'_>) -> Option<Value> {
    if let Some(t) = f.as_text_field() {
        return (!t.is_password()).then(|| Value::Text(t.value()));
    }
    if let Some(c) = f.as_checkbox_field() {
        return button(c.appearance_stream(), c.group_value());
    }
    if let Some(c) = f.as_radio_button_field() {
        return button(c.appearance_stream(), c.group_value());
    }
    if let Some(c) = f.as_combo_box_field() {
        return Some(Value::Text(c.value()));
    }
    if let Some(l) = f.as_list_box_field() {
        let options = l.options();
        if options.len() > MAX_OVERLAY_ITEMS {
            return None;
        }
        let mut selected = Vec::new();
        for i in options.as_range() {
            if options.get(i).ok()?.is_set() {
                selected.push(i)
            }
        }
        return Some(Value::Choice(l.value(), selected));
    }
    None
}
fn note_value(a: &PdfPageAnnotation<'_>) -> Option<Value> {
    use PdfPageAnnotationType as Type;
    match a.annotation_type() {
        Type::Link => {}
        Type::Text
        | Type::FreeText
        | Type::Line
        | Type::Square
        | Type::Circle
        | Type::Polygon
        | Type::Polyline
        | Type::Highlight
        | Type::Underline
        | Type::Squiggly
        | Type::Strikeout
        | Type::Stamp
        | Type::Caret
        | Type::Ink
        | Type::Popup => return Some(Value::Comment(a.contents())),
        // The caption of an attachment or media object is not its payload.
        _ => return None,
    }
    let link = a.as_link_annotation()?.link().ok()?;
    if let Some(action) = link.action() {
        if let Some(u) = action.as_uri_action() {
            return Some(Value::Uri(u.uri().ok()?));
        }
        if let Some(d) = action.as_local_destination_action() {
            return Some(Value::Destination(d.destination().ok()?.page_index().ok()?));
        }
        return None;
    }
    Some(Value::Destination(link.destination()?.page_index().ok()?))
}

fn bounds(a: &PdfPageAnnotation<'_>, p: &PageInput) -> Option<Rect> {
    let [xx, yx, xy, yy, x0, y0] = p.pdf_to_view?;
    let r = a.bounds().ok()?;
    let (mut l, mut t, mut right, mut bottom) = (
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    );
    for x in [r.left().value, r.right().value] {
        for y in [r.top().value, r.bottom().value] {
            let u = xx * x + xy * y + x0;
            let v = yx * x + yy * y + y0;
            if !u.is_finite() || !v.is_finite() {
                return None;
            }
            l = l.min(u);
            t = t.min(v);
            right = right.max(u);
            bottom = bottom.max(v);
        }
    }
    let (l, t, right, bottom) = (
        l.max(0.),
        t.max(0.),
        right.min(p.width),
        bottom.min(p.height),
    );
    (l < right && t < bottom).then(|| Rect::from_edges(l, t, right, bottom))
}

pub(super) fn survey(page: Option<&PdfPage<'_>>, input: Option<&PageInput>) -> Collection {
    use PdfPageAnnotationType as Type;
    let mut out = Collection::default();
    let (Some(page), Some(p)) = (page, input) else {
        return out;
    };
    let all = page.annotations();
    let mut partial = all.len() > MAX_OVERLAY_ITEMS;
    for index in 0..all.len().min(MAX_OVERLAY_ITEMS) {
        let Ok(a) = all.get(index) else {
            partial = true;
            continue;
        };
        let field = a.as_form_field();
        let widget = matches!(a.annotation_type(), Type::Widget | Type::XfaWidget);
        let (list, kind, value, name) = if widget {
            let kind = field.map_or_else(
                || "UnknownField".into(),
                |f| format!("{:?}", f.field_type()),
            );
            (
                &mut out.forms,
                kind,
                field.and_then(field_value),
                field.and_then(|f| f.name()),
            )
        } else {
            (
                &mut out.notes,
                format!("{:?}", a.annotation_type()),
                note_value(&a),
                a.name(),
            )
        };
        let at = Address {
            page: p.number,
            index,
            kind,
            bbox: bounds(&a, p),
            hidden: a.is_hidden() || a.is_printable_but_not_viewable(),
        };
        if value.is_none() || at.bbox.is_none() {
            list.incomplete = Some(p.number);
        }
        list.list.push(Item {
            at,
            name: name.filter(|s| !s.is_empty()),
            value,
            author: a.creator(),
            locked: a.is_locked(),
            read_only: a.is_read_only() || field.is_some_and(|f| f.is_read_only()),
        });
    }
    if partial {
        out.forms.incomplete = Some(p.number);
        out.notes.incomplete = Some(p.number);
    }
    out
}

// Each key has to be unique on BOTH pages. Many check boxes have
// the same qualified name. Ordinal positions do not identify them.
fn unique<'a, K: Ord>(
    items: &'a [Item],
    key: impl Fn(&'a Item) -> Option<K>,
) -> BTreeMap<K, Option<usize>> {
    let mut map = BTreeMap::new();
    for (i, x) in items.iter().enumerate() {
        if let Some(k) = key(x) {
            map.entry(k)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(i));
        }
    }
    map
}

fn named(x: &Item) -> Option<(&str, &str)> {
    Some((&x.at.kind, x.name.as_deref()?))
}
fn placed(x: &Item) -> Option<(&str, [u32; 4])> {
    let r = x.at.bbox?;
    Some((&x.at.kind, [r.x, r.y, r.w, r.h].map(f32::to_bits)))
}

impl Survey {
    fn push(&mut self, d: Difference) {
        if self.differences.len() < MAX_OVERLAY_ITEMS {
            self.differences.push(d)
        } else {
            self.omitted += 1;
        }
    }
    pub(super) fn extend(&mut self, l: Items, r: Items, uncertain: bool) {
        self.left_unreadable_values += l.list.iter().filter(|x| x.value.is_none()).count();
        self.right_unreadable_values += r.list.iter().filter(|x| x.value.is_none()).count();
        self.left_items += l.list.len();
        self.right_items += r.list.len();
        self.left_incomplete_pages.extend(l.incomplete);
        self.right_incomplete_pages.extend(r.incomplete);
        let mut targets = vec![None; l.list.len()];
        let mut used = vec![false; r.list.len()];
        let mut bind = |i: usize, j: usize| {
            if targets[i].is_none() && !used[j] {
                targets[i] = Some(j);
                used[j] = true;
            }
        };
        let keys = unique(&r.list, named);
        for (k, i) in unique(&l.list, named) {
            if let (Some(i), Some(&Some(j))) = (i, keys.get(&k)) {
                bind(i, j);
            }
        }
        let boxes = unique(&r.list, placed);
        for (k, i) in unique(&l.list, placed) {
            if let (Some(i), Some(&Some(j))) = (i, boxes.get(&k))
                && l.list[i].name == r.list[j].name
            {
                bind(i, j);
            }
        }
        // A radio group exposes one /V on every sibling. When a widget's
        // /AS changed, report that widget instead of also firing on every
        // unselected sibling. If /V alone changed, keep it under review.
        let changed_groups: std::collections::HashSet<_> = targets
            .iter()
            .enumerate()
            .filter_map(|(i, j)| {
                let x = &l.list[i];
                let y = &r.list[(*j)?];
                if compare_values(x.value.as_ref(), y.value.as_ref()) != (Some(true), Some(true)) {
                    return None;
                }
                Some((x.at.kind.clone(), x.name.clone()?))
            })
            .collect();
        let mut others: Vec<_> = r.list.into_iter().map(Some).collect();
        for (x, target) in l.list.into_iter().zip(targets) {
            let Some(y) = target.and_then(|i| others[i].take()) else {
                self.push(Difference {
                    left: Some(x.at),
                    right: None,
                    value_changed: None,
                    group_value_changed: None,
                    attributes_changed: None,
                    uncertain: true,
                });
                continue;
            };
            let attrs = x.at.bbox != y.at.bbox
                || x.at.hidden != y.at.hidden
                || x.locked != y.locked
                || x.author != y.author
                || x.read_only != y.read_only;
            let (changed, group) = compare_values(x.value.as_ref(), y.value.as_ref());
            if !attrs
                && group == Some(true)
                && changed == Some(false)
                && x.name
                    .as_ref()
                    .is_some_and(|n| changed_groups.contains(&(x.at.kind.clone(), n.clone())))
            {
                continue;
            }
            if !attrs && x.value.is_none() && y.value.is_none() {
                self.unverified_pairs += 1;
            } else if attrs || changed != Some(false) || group == Some(true) {
                let uncertain = uncertain
                    || changed.is_none()
                    || x.at.hidden
                    || y.at.hidden
                    || x.at.bbox.is_none()
                    || y.at.bbox.is_none()
                    || group.is_some_and(|g| Some(g) != changed);
                self.push(Difference {
                    left: Some(x.at),
                    right: Some(y.at),
                    value_changed: changed,
                    group_value_changed: group,
                    attributes_changed: Some(attrs),
                    uncertain,
                });
            }
        }
        for y in others.into_iter().flatten() {
            self.push(Difference {
                left: None,
                right: Some(y.at),
                value_changed: None,
                group_value_changed: None,
                attributes_changed: None,
                uncertain: true,
            });
        }
    }
}
