//! What the caller wants: read from a JSON Schema, an example record or a plain
//! list of names into one tree of fields.
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    Number,
    Integer,
    Boolean,
    Date,
    Choice(Vec<String>),
    Object(Vec<Field>),
    List(Box<Field>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub kind: Kind,
    /// Phrases that may be printed as this field's caption, best first.
    pub captions: Vec<String>,
    /// Phrases the description warns about.
    pub avoid: Vec<String>,
    /// Parts of the document the description places the field in.
    pub sections: Vec<String>,
    /// Example values given by the caller.
    pub examples: Vec<String>,
    pub about: String,
    /// The schema allows null.
    pub nullable: bool,
    /// The numbers that a form prints for the field.
    pub number: super::number::Number,
    /// Quoted sentences with blanks: ____ miles from ____.
    pub sentences: Vec<String>,
    /// Captions that corrected documents print for the field.
    pub learned: Vec<super::learn::Learned>,
}

impl Field {
    pub fn leaf(&self) -> bool {
        !matches!(self.kind, Kind::Object(_) | Kind::List(_))
    }

    pub fn children(&self) -> &[Field] {
        match &self.kind {
            Kind::Object(fields) => fields,
            Kind::List(item) => item.children(),
            _ => &[],
        }
    }
}

const DEEPEST: usize = 12;

/// Read a schema from its text: a JSON Schema, an example record in JSON, or
/// names separated by commas or line breaks. `lines.amount` and
/// `lines[].amount` describe a list of records.
pub fn read(source: &str) -> Result<Field, String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("The schema is empty".into());
    }
    if trimmed.starts_with(['{', '[']) {
        let value: Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("The schema is not valid JSON: {e}"))?;
        return from_value(&value);
    }
    from_names(trimmed.split([',', '\n', ';']))
}

fn from_value(value: &Value) -> Result<Field, String> {
    let declared = value.get("properties").is_some_and(Value::is_object)
        || value.get("$ref").is_some()
        || value.get("$defs").is_some()
        || (value
            .get("type")
            .is_some_and(|t| t == "array" || t == "object")
            && (value.get("items").is_some() || value.get("properties").is_some()));
    let field = if declared {
        declared_field("", value, value, 0)
    } else if let Value::Array(items) = value
        && !items.is_empty()
        && items.iter().all(Value::is_string)
    {
        return from_names(items.iter().filter_map(Value::as_str));
    } else {
        example("", value, 0)
    };
    if field.children().is_empty() {
        return Err("The schema names no fields".into());
    }
    Ok(field)
}

fn from_names<'a>(names: impl Iterator<Item = &'a str>) -> Result<Field, String> {
    let mut root: Vec<Field> = Vec::new();
    for name in names {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let mut here = &mut root;
        let parts: Vec<&str> = name
            .split('.')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        for (i, part) in parts.iter().enumerate() {
            let bare = part.trim_end_matches("[]");
            let last = i + 1 == parts.len();
            let at = here.iter().position(|f| f.name == bare).unwrap_or_else(|| {
                let kind = if last {
                    Kind::Text
                } else {
                    let item = plain("", Kind::Object(vec![]));
                    Kind::List(Box::new(item))
                };
                here.push(plain(bare, kind));
                here.len() - 1
            });
            if last {
                break;
            }
            let Kind::List(item) = &mut here[at].kind else {
                return Err(format!("{bare} is both a value and a list"));
            };
            let Kind::Object(fields) = &mut item.kind else {
                unreachable!("a list made here holds records")
            };
            here = fields;
        }
    }
    if root.is_empty() {
        return Err("The schema names no fields".into());
    }
    Ok(plain("", Kind::Object(root)))
}

fn plain(name: &str, kind: Kind) -> Field {
    let (number, words) = super::number::named(name);
    Field {
        name: name.into(),
        captions: if name.is_empty() { vec![] } else { vec![words] },
        avoid: vec![],
        sections: vec![],
        examples: vec![],
        about: String::new(),
        kind,
        nullable: false,
        number,
        sentences: vec![],
        learned: vec![],
    }
}

fn example(name: &str, value: &Value, depth: usize) -> Field {
    let kind = match value {
        _ if depth > DEEPEST => Kind::Text,
        Value::Object(map) => {
            Kind::Object(map.iter().map(|(k, v)| example(k, v, depth + 1)).collect())
        }
        Value::Array(items) => {
            let first = items.first().unwrap_or(&Value::Null);
            Kind::List(Box::new(example("", first, depth + 1)))
        }
        Value::Bool(_) => Kind::Boolean,
        Value::Number(_) => Kind::Number,
        _ => Kind::Text,
    };
    let mut field = plain(name, kind);
    if let Value::String(s) = value
        && !s.trim().is_empty()
    {
        field.examples.push(s.trim().into());
    }
    field
}

fn follow<'a>(mut schema: &'a Value, root: &'a Value) -> &'a Value {
    for _ in 0..DEEPEST {
        let Some(path) = schema.get("$ref").and_then(Value::as_str) else {
            break;
        };
        let Some(next) = path.strip_prefix('#').and_then(|p| root.pointer(p)) else {
            break;
        };
        schema = next;
    }
    schema
}

fn declared_field(name: &str, schema: &Value, root: &Value, depth: usize) -> Field {
    let said = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
    let mut about = said(schema, "description");
    let mut title = said(schema, "title");
    let mut body = follow(schema, root);
    let mut nullable = false;
    // A nullable or combined type: take the first branch that is not null.
    for _ in 0..DEEPEST {
        about = about.or_else(|| said(body, "description"));
        title = title.or_else(|| said(body, "title"));
        nullable |= null(body);
        let branch = ["anyOf", "oneOf", "allOf"].iter().find_map(|k| {
            body.get(k)?
                .as_array()?
                .iter()
                .map(|b| follow(b, root))
                .find(|b| b.get("type").is_none_or(|t| t != "null"))
        });
        match branch {
            Some(next) if body.get("properties").is_none() => body = next,
            _ => break,
        }
    }
    about = about.or_else(|| said(body, "description"));
    let named = |t: &str| match body.get("type") {
        Some(Value::String(s)) => s == t,
        Some(Value::Array(all)) => all.iter().any(|x| x == t),
        _ => false,
    };
    let options = body.get("enum").and_then(Value::as_array).map(|all| {
        all.iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    let format = body.get("format").and_then(Value::as_str).unwrap_or("");
    let kind = if depth > DEEPEST {
        Kind::Text
    } else if let Some(Value::Object(map)) = body.get("properties") {
        Kind::Object(fields(map, root, depth))
    } else if named("array") || body.get("items").is_some() {
        let item = body.get("items").unwrap_or(&Value::Null);
        Kind::List(Box::new(declared_field("", item, root, depth + 1)))
    } else if let Some(options) = options.filter(|o| !o.is_empty()) {
        Kind::Choice(options)
    } else if named("boolean") {
        Kind::Boolean
    } else if named("integer") {
        Kind::Integer
    } else if named("number") {
        Kind::Number
    } else if format.starts_with("date") {
        Kind::Date
    } else {
        Kind::Text
    };
    let about = about.unwrap_or_default();
    let mut field = plain(name, kind);
    if let Some(title) = title.filter(|t| !t.is_empty() && !name.is_empty()) {
        field.captions.push(title);
    }
    described(&about, &mut field);
    if let Some(Value::Array(examples)) = body.get("examples") {
        field
            .examples
            .extend(examples.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    let told = super::number::told(&about);
    field.number.item = field.number.item.take().or(told.item);
    field.number.part = field.number.part.take().or(told.part);
    field.about = about;
    field.nullable = nullable || null(body);
    field
}

/// Whether a schema allows null, by its type or by one of its branches.
fn null(schema: &Value) -> bool {
    let named = |v: &Value| match v.get("type") {
        Some(Value::String(s)) => s == "null",
        Some(Value::Array(all)) => all.iter().any(|x| x == "null"),
        _ => false,
    };
    let any = |k: &str| {
        let all = schema.get(k).and_then(Value::as_array);
        all.is_some_and(|all| all.iter().any(named))
    };
    named(schema) || any("anyOf") || any("oneOf")
}

fn fields(map: &Map<String, Value>, root: &Value, depth: usize) -> Vec<Field> {
    map.iter()
        .map(|(k, v)| declared_field(k, v, root, depth + 1))
        .collect()
}

/// Descriptions quote what is printed. A quotation after "e.g." is a value, one
/// in a sentence that says "not" or "confuse" is a neighbour to avoid, any
/// other is a caption.
fn described(about: &str, field: &mut Field) {
    let mut avoiding = false;
    let mut sampling = false;
    let mut depth = 0usize;
    let chars: Vec<char> = about.chars().collect();
    let mut i = 0;
    let mut sentence = String::new();
    while i < chars.len() {
        let c = chars[i];
        let before = i.checked_sub(1).map_or(' ', |j| chars[j]);
        let opens = matches!(c, '\'' | '"' | '“' | '‘' | '`') && !before.is_alphanumeric();
        if opens {
            let close = match c {
                '“' => '”',
                '‘' => '’',
                other => other,
            };
            // The closing mark is followed by no letter, so "Operator's Name" stays whole.
            let end = (i + 1..chars.len().min(i + 240)).find(|&j| {
                chars[j] == close && chars.get(j + 1).is_none_or(|n| !n.is_alphanumeric())
            });
            if let Some(end) = end {
                let phrase: String = chars[i + 1..end].iter().collect();
                let phrase = phrase.trim().to_owned();
                if !phrase.is_empty() {
                    let after: String = chars[end + 1..chars.len().min(end + 24)].iter().collect();
                    let after = after.trim_start().to_lowercase();
                    let place = [
                        "section", "block", "area", "part", "panel", "group", "heading", "banner",
                        "page",
                    ]
                    .iter()
                    .any(|w| after.starts_with(w))
                        || (after.starts_with("box")
                            && ["in the ", "under the ", "inside the "]
                                .iter()
                                .any(|w| sentence.ends_with(w)));
                    if phrase.contains("__") {
                        if field.sentences.len() < 4 && !avoiding {
                            field.sentences.push(phrase);
                        }
                        i = end + 1;
                        continue;
                    }
                    // The two answers of a question are no caption for it.
                    if super::value::ticked(&phrase).is_some() {
                        i = end + 1;
                        continue;
                    }
                    let list = if avoiding {
                        &mut field.avoid
                    } else if place {
                        &mut field.sections
                    } else if sampling {
                        &mut field.examples
                    } else {
                        &mut field.captions
                    };
                    if list.len() < 24 && !list.contains(&phrase) {
                        list.push(phrase);
                    }
                }
                i = end + 1;
                continue;
            }
        }
        sentence.extend(c.to_lowercase());
        match c {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                sampling = false;
            }
            '.' | ';' if depth == 0 && chars.get(i + 1).is_none_or(|n| n.is_whitespace()) => {
                let abbreviated = ["e.g.", "i.e.", "no.", "vs.", "etc.", "incl."]
                    .iter()
                    .any(|a| sentence.ends_with(a));
                if !abbreviated {
                    avoiding = false;
                    sampling = false;
                    sentence.clear();
                }
            }
            _ => {}
        }
        if [
            "e.g.",
            "for example",
            "such as",
            "example:",
            "examples:",
            "format like",
        ]
        .iter()
        .any(|s| sentence.ends_with(s))
        {
            sampling = true;
        }
        if [
            "confuse",
            "do not",
            "don't",
            "never",
            "exclude",
            "ignore",
            "rather than",
            "instead of",
            "distinct from",
            "different from",
            "not the",
            ", not",
        ]
        .iter()
        .any(|s| sentence.ends_with(s))
        {
            avoiding = true;
        }
        if [
            "alias:",
            "aliases:",
            "also called",
            "labels",
            "labelled",
            "labeled",
            "captioned",
        ]
        .iter()
        .any(|s| sentence.ends_with(s))
        {
            sampling = false;
            // Unquoted lists of other names: Aliases: agency, department, issuer.
            if sentence.ends_with("aliases:") || sentence.ends_with("alias:") {
                let rest: String = chars[i + 1..].iter().collect();
                let stop = rest.find(['.', ';', '(']).unwrap_or(rest.len());
                for name in rest[..stop].split([',', '/']) {
                    let name = name.trim().trim_matches(['\'', '"']);
                    if !name.is_empty()
                        && name.len() <= 60
                        && !field.captions.iter().any(|c| c == name)
                    {
                        field.captions.push(name.into());
                    }
                }
                i += 1 + rest[..stop].chars().count();
                continue;
            }
        }
        i += 1;
    }
}
