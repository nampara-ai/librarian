//! Words as captions and schema keys use them: split, folded, and mapped to one
//! spelling for the abbreviations and translations that business documents share.

/// Each line holds spellings of one idea. The first is the canonical token.
const SAME: &[&[&str]] = &[
    &[
        "number", "no", "nr", "num", "nbr", "numero", "nummer", "numéro", "número", "nº", "n°", "№",
    ],
    &["date", "dt", "dated", "datum", "fecha", "dato", "data"],
    &[
        "amount", "amt", "betrag", "importe", "montant", "importo", "bedrag", "valor",
    ],
    &[
        "total",
        "totals",
        "tot",
        "gesamt",
        "summe",
        "totaal",
        "totale",
        "gesamtbetrag",
    ],
    &[
        "invoice", "inv", "rechnung", "factura", "facture", "fattura", "factuur", "fatura", "bill",
    ],
    &["name", "nombre", "nom", "nome", "naam"],
    &[
        "address",
        "addr",
        "adresse",
        "anschrift",
        "dirección",
        "direccion",
        "indirizzo",
        "endereço",
        "adres",
    ],
    &[
        "quantity",
        "qty",
        "menge",
        "cantidad",
        "quantité",
        "quantità",
        "aantal",
        "quantidade",
        "anzahl",
    ],
    &[
        "price", "preis", "precio", "prix", "prezzo", "prijs", "preço",
    ],
    &[
        "tax", "vat", "steuer", "mwst", "ust", "iva", "tva", "btw", "gst", "impuesto",
    ],
    &[
        "customer", "client", "kunde", "kunden", "cliente", "klant", "buyer",
    ],
    &[
        "supplier",
        "vendor",
        "seller",
        "lieferant",
        "proveedor",
        "fournisseur",
        "fornitore",
    ],
    &[
        "description",
        "desc",
        "descr",
        "beschreibung",
        "bezeichnung",
        "descripción",
        "désignation",
        "descrizione",
        "omschrijving",
        "particulars",
    ],
    &[
        "phone",
        "telephone",
        "tel",
        "telefon",
        "teléfono",
        "téléphone",
        "telefono",
        "ph",
        "mobile",
    ],
    &["fax", "telefax"],
    &["email", "mail"],
    &["street", "straße", "strasse", "calle", "rue", "via"],
    &[
        "city", "town", "ort", "stadt", "ciudad", "ville", "città", "plaats",
    ],
    &["zip", "postal", "postcode", "plz"],
    &["country", "land", "pais", "país", "pays", "paese"],
    &["percent", "percentage", "pct", "%", "prozent"],
    &[
        "account", "acct", "acc", "konto", "cuenta", "compte", "conto",
    ],
    &["balance", "bal", "saldo", "solde"],
    &[
        "payment",
        "pmt",
        "pymt",
        "zahlung",
        "pago",
        "paiement",
        "pagamento",
    ],
    &[
        "due",
        "fällig",
        "fälligkeit",
        "vencimiento",
        "échéance",
        "scadenza",
    ],
    &["birth", "geburt", "nacimiento", "naissance", "nascita"],
    &["identifier", "id", "ident"],
    &["reference", "ref", "referenz", "referencia", "référence"],
    &["organization", "org", "organisation"],
    &["company", "co", "firma", "empresa", "société", "azienda"],
    &["department", "dept", "abteilung"],
    &["authorization", "auth"],
    &["insurance", "ins", "versicherung", "seguro", "assurance"],
    &["security", "sec"],
    &["social", "soc"],
    &["manufacturer", "mfr", "mfg", "hersteller", "fabricante"],
    &["maximum", "max"],
    &["minimum", "min"],
    &["average", "avg"],
    &["weight", "wt", "gewicht", "peso", "poids"],
    &["gross", "brutto", "bruto", "brut"],
    &["net", "netto", "neto"],
    &[
        "discount",
        "disc",
        "rabatt",
        "descuento",
        "remise",
        "sconto",
    ],
    &[
        "item",
        "itm",
        "artikel",
        "artículo",
        "article",
        "pos",
        "position",
    ],
    &["unit", "uom", "einheit", "unidad", "unité"],
    &["order", "bestellung", "pedido", "commande", "ordine"],
    &["purchase", "po"],
    &["receipt", "recibo", "quittung", "reçu", "ricevuta"],
    &[
        "quotation",
        "quote",
        "angebot",
        "cotización",
        "devis",
        "preventivo",
        "offerte",
    ],
    &["page", "seite", "página", "pagina"],
    &["signature", "unterschrift", "firma"],
    &[
        "start",
        "begin",
        "beginning",
        "from",
        "beginn",
        "von",
        "desde",
    ],
    &[
        "end", "ending", "to", "thru", "through", "bis", "ende", "hasta",
    ],
    &["year", "yr", "jahr", "año", "année", "anno"],
    &["month", "mo", "monat", "mes", "mois"],
    &["first", "1st"],
    &["second", "2nd"],
    &["code", "cd"],
    &["patient", "pt"],
    &["location", "loc"],
    &["distance", "dist"],
    &["estimate", "est", "estimated"],
    &["previous", "prev", "prior"],
    &["received", "recd", "rcvd"],
    &["authorized", "authorised"],
    &["principal", "prin", "prn"],
    &["shares", "share", "shs"],
    &["vehicle", "veh"],
    &["odometer", "mileage"],
    &["yes", "ja", "si", "sí", "oui"],
];

/// Joining words. They carry almost no evidence.
/// Captions of the same thing that share no word with the key. The words of a key
/// stand in the order of the alphabet, as `tokens` gives them.
const ALSO: &[(&[&str], &[&str])] = &[
    (
        &["customer", "customer name"],
        &["bill to", "billed to", "sold to", "invoice to", "credit to"],
    ),
    (
        &[
            "number order",
            "number order purchase",
            "number purchase",
            "order purchase",
        ],
        &[
            "purchase order number",
            "purchase number",
            "purchase order",
            "order number",
            "your order",
            "customer order",
        ],
    ),
    (
        &["number quotation"],
        &[
            "quotation number",
            "quotation",
            "estimate number",
            "offer number",
        ],
    ),
    (
        &["delivery number"],
        &[
            "delivery note number",
            "delivery note",
            "dispatch number",
            "waybill number",
        ],
    ),
    (
        &["until valid"],
        &[
            "valid through",
            "expires",
            "expires on",
            "expiry date",
            "expiration date",
        ],
    ),
    (
        &["balance opening"],
        &[
            "beginning balance",
            "balance brought forward",
            "previous balance",
        ],
    ),
    (
        &["balance closing"],
        &["ending balance", "new balance", "balance carried forward"],
    ),
    (&["account holder"], &["account name", "name of account"]),
    (&["supplier", "name supplier"], &["sold by", "issued by"]),
    (
        &[
            "total",
            "amount total",
            "invoice total",
            "due total",
            "amount due",
            "balance due",
            "amount due total",
        ],
        &[
            "total due",
            "amount due",
            "balance due",
            "amount payable",
            "grand total",
            "total credit",
            "total payable",
            "total including tax",
            "total inclusive",
            "total tax inclusive",
            "total tax included",
        ],
    ),
    (
        &[
            "subtotal",
            "amount subtotal",
            "sub total",
            "amount net",
            "net total",
        ],
        &[
            "subtotal",
            "sub total",
            "total excluding tax",
            "total exclusive",
            "total before tax",
            "net amount",
            "net total",
        ],
    ),
    (
        &["tax", "amount tax", "sales tax", "tax total"],
        &["tax", "total tax", "tax amount", "sales tax"],
    ),
    (&["date due", "date due payment"], &["pay by", "payable by"]),
    (
        &[
            "date",
            "date invoice",
            "date issue",
            "credit date note",
            "date document",
            "date statement",
            "date receipt",
            "date quotation",
        ],
        &[
            "date",
            "issued",
            "issued on",
            "issue date",
            "tax date",
            "document date",
            "invoice date",
            "credit date",
        ],
    ),
    (
        &[
            "invoice number",
            "identifier invoice",
            "invoice",
            "credit note number",
        ],
        &[
            "tax invoice number",
            "document number",
            "credit note number",
        ],
    ),
    (
        &["description", "description item"],
        &["item", "product", "service", "details", "article"],
    ),
    (
        &["item", "product", "item name", "name product"],
        &["description", "product", "article"],
    ),
    (&["quantity"], &["units", "pieces", "pcs"]),
    (
        &["price unit"],
        &["rate", "price", "price each", "unit cost"],
    ),
    (
        &["line total", "amount line", "price total", "amount"],
        &["amount", "total", "extended", "extended price"],
    ),
];

pub fn also(name: &str) -> &'static [&'static str] {
    let mut words = tokens(name);
    words.sort();
    let name = words.join(" ");
    let of = |a: &&(&[&str], &[&str])| a.0.contains(&name.as_str());
    ALSO.iter().find(of).map_or(&[], |a| a.1)
}

const LIGHT: &[&str] = &[
    "per", "the", "of", "a", "an", "in", "on", "for", "and", "or", "by", "with", "at", "is", "as",
    "be", "are", "was", "if", "any", "this", "that", "your", "our", "der", "die", "das", "und",
    "de", "la", "le", "el", "du", "des", "del", "di", "et", "y", "e", "s",
];

/// Codes of money that are no words: Amount ZAR says Amount.
const MONEY: &[&str] = &[
    "usd", "eur", "gbp", "zar", "nad", "zmw", "chf", "cad", "aud", "nzd", "jpy", "cny", "inr",
    "sek", "nok", "dkk", "pln", "czk", "huf", "brl", "mxn", "sgd", "hkd",
];

pub fn light(token: &str) -> bool {
    LIGHT.contains(&token) || MONEY.contains(&token)
}

fn canonical(token: &str) -> String {
    for group in SAME {
        if group.contains(&token) {
            return group[0].to_owned();
        }
    }
    // One English plural. "address" and "status" keep their s.
    if token.len() > 3
        && token.ends_with('s')
        && !token.ends_with("ss")
        && !token.ends_with("us")
        && !token.ends_with("is")
    {
        let single = &token[..token.len() - 1];
        for group in SAME {
            if group.contains(&single) {
                return group[0].to_owned();
            }
        }
        return single.to_owned();
    }
    token.to_owned()
}

/// Whether a word stands before a number that it names: Tel, No, Contrib.
pub fn announces(word: &str) -> bool {
    let own = word.trim_matches(|c: char| !c.is_alphanumeric());
    let kind = |t: &String| matches!(t.as_str(), "number" | "phone" | "fax" | "tax" | "account");
    tokens(own).last().is_some_and(kind) || super::plain::taxpayers(own).is_some()
}

/// Lower-case tokens of a caption or a key. Handles snake_case, camelCase,
/// digits beside letters, and the marks # and %.
pub fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut previous = ' ';
    let push = |word: &mut String, out: &mut Vec<String>| {
        if !word.is_empty() {
            out.push(canonical(&std::mem::take(word)));
        }
    };
    // The only common word that is written with a capital inside.
    let text = text.replace("MwSt", "Mwst");
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '#' => {
                push(&mut current, &mut out);
                out.push("number".into());
            }
            '%' => {
                push(&mut current, &mut out);
                out.push("percent".into());
            }
            // An apostrophe and the dots of an abbreviation join: Operator's, P.O.
            '\'' | '’' => {}
            '.' if previous.is_alphabetic()
                && letters.peek().is_some_and(|n| n.is_alphabetic()) => {}
            _ if c.is_alphanumeric() || c == '°' || c == 'º' => {
                if (previous.is_lowercase() && c.is_uppercase())
                    || (previous.is_ascii_digit() && c.is_alphabetic() && current.len() > 1)
                {
                    push(&mut current, &mut out);
                }
                current.extend(c.to_lowercase());
            }
            _ => push(&mut current, &mut out),
        }
        previous = c;
    }
    push(&mut current, &mut out);
    out
}

/// Likeness of two canonical tokens between 0 and 1.
pub fn alike(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.;
    }
    let (short, long) = if a.chars().count() <= b.chars().count() {
        (a, b)
    } else {
        (b, a)
    };
    let n = short.chars().count();
    if n < 3
        || short.bytes().any(|b| b.is_ascii_digit())
        || long.bytes().any(|b| b.is_ascii_digit())
    {
        return 0.;
    }
    if long.starts_with(short) {
        // An abbreviation cut from the front: perm for permit, calc for calculated.
        return if n >= 4 { 0.85 } else { 0.6 };
    }
    let common = short
        .chars()
        .zip(long.chars())
        .take_while(|(x, y)| x == y)
        .count();
    // The same stem with two endings: completed and completion.
    if common >= 5 && common * 3 >= long.chars().count() * 2 - 1 {
        return 0.8;
    }
    let grams = |s: &str| -> Vec<(char, char)> {
        let c: Vec<char> = s.chars().collect();
        c.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (x, mut y) = (grams(short), grams(long));
    let total = x.len() + y.len();
    let mut same = 0;
    for g in &x {
        if let Some(i) = y.iter().position(|h| h == g) {
            y.swap_remove(i);
            same += 2;
        }
    }
    let dice = same as f32 / total as f32;
    // A misprint or a reading error of one letter, not a different word.
    if n >= 5 && dice >= 0.72 {
        dice * 0.9
    } else {
        0.
    }
}

/// Whether two words are one, a single letter read wrong included.
pub fn nearly(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    a.len() == b.len() && a.len() >= 4 && a.iter().zip(&b).filter(|(x, y)| x != y).count() == 1
}
