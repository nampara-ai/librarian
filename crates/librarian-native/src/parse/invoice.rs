//! Reads the data of an electronic invoice (Factur-X, ZUGFeRD, XRechnung, Peppol).
use librarian_core::layout::invoice::{Invoice, Item, Party, Stated, Tax, Totals};
use roxmltree::{Document, Node, NodeId};
use std::{cell::RefCell, collections::HashSet, io::Read, path::Path};

/// No invoice comes near this size.
const MOST: usize = 256 << 20;

/// The first element down a path. A step can name two forms of the same element.
fn at<'a, 'b>(node: Node<'a, 'b>, path: &str) -> Option<Node<'a, 'b>> {
    all(node, path).into_iter().next()
}

fn all<'a, 'b>(node: Node<'a, 'b>, path: &str) -> Vec<Node<'a, 'b>> {
    path.split('/').fold(vec![node], |nodes, step| {
        let named = |child: &Node| {
            child.is_element() && step.split('|').any(|name| child.tag_name().name() == name)
        };
        let children = nodes.into_iter().flat_map(|node| node.children());
        children.filter(named).collect()
    })
}

/// The text of an element. A date gets the form `2026-01-31`.
fn content(node: Node) -> Option<String> {
    let parts = node.children().filter(Node::is_text);
    let text: String = parts.filter_map(|part| part.text()).collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let day = matches!(node.tag_name().name(), "DateTimeString" | "DateString");
    let day = day && text.len() == 8;
    if day && text.bytes().all(|b| b.is_ascii_digit()) {
        return Some(format!("{}-{}-{}", &text[..4], &text[4..6], &text[6..]));
    }
    (!text.is_empty()).then_some(text)
}

/// Remembers which elements were read into a field.
#[derive(Default)]
struct Taken(RefCell<HashSet<NodeId>>);

impl Taken {
    fn take(&self, node: Node) -> Option<String> {
        let text = content(node)?;
        self.0.borrow_mut().insert(node.id());
        Some(text)
    }

    fn text(&self, node: Node, path: &str) -> Option<String> {
        all(node, path).into_iter().find_map(|node| self.take(node))
    }

    fn field(&self, node: Node, path: &str) -> Option<Stated> {
        self.text(node, path).map(Stated::from)
    }
}

fn decoded(data: &[u8]) -> Option<String> {
    let wide = |of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = data[2..]
            .chunks_exact(2)
            .map(|b| of([b[0], b[1]]))
            .collect();
        String::from_utf16(&units).ok()
    };
    match data {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => {
            let text = String::from_utf8_lossy(data);
            Some(text.trim_start_matches('\u{feff}').to_owned())
        }
    }
}

/// Whether the beginning of a file is that of an invoice.
pub fn begins(path: &Path) -> bool {
    let mut head = Vec::new();
    let file = std::fs::File::open(path).map(|file| file.take(8192).read_to_end(&mut head));
    let start = file.ok().and_then(|_| decoded(&head)).unwrap_or_default();
    let ubl = "urn:oasis:names:specification:ubl:schema:xsd:";
    start.contains(":CrossIndustryInvoice:")
        || start.contains(":CrossIndustryDocument:")
        || start.contains(&format!("{ubl}Invoice-2"))
        || start.contains(&format!("{ubl}CreditNote-2"))
}

/// A value that no field of the invoice holds.
pub struct Other {
    /// The names of the elements around it, without those of the root.
    pub path: Vec<String>,
    pub notes: Vec<String>,
    pub value: String,
}

/// A file packed into the invoice.
pub struct Packed {
    pub name: String,
    pub data: String,
}

pub struct Found {
    pub invoice: Invoice,
    pub others: Vec<Other>,
    pub packed: Vec<Packed>,
    /// The letters of all values, without packed files.
    pub letters: u64,
}

/// The invoice that an XML file states, or nothing if it is another kind of file.
pub fn read(name: &str, data: &[u8]) -> Option<Found> {
    if data.len() > MOST {
        return None;
    }
    let source = decoded(data)?;
    // Entities are not expanded: a file with a document type is refused.
    let xml = Document::parse(&source).ok()?;
    let root = xml.root_element();
    let taken = Taken::default();
    let mut invoice = match root.tag_name().name() {
        "CrossIndustryInvoice" | "CrossIndustryDocument" => cii(&taken, root),
        "Invoice" | "CreditNote" if at(root, "LegalMonetaryTotal").is_some() => ubl(&taken, root),
        _ => return None,
    };
    invoice.file = name.to_owned();
    let (mut others, mut packed, mut letters) = (Vec::new(), Vec::new(), 0);
    for node in root.descendants().filter(Node::is_element) {
        let Some(value) = content(node) else {
            continue;
        };
        // A code or a number of something can look like an amount.
        let named = ["Code", "ID", "Date", "DateTimeString", "Zone", "Number"];
        if !named
            .iter()
            .any(|end| node.tag_name().name().ends_with(end))
            && value.bytes().any(|b| b.is_ascii_digit())
            && (value.bytes()).all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+'))
        {
            invoice.numbers.push(value.clone());
        }
        if let Some(name) = node.attribute("filename") {
            packed.push(Packed {
                name: name.to_owned(),
                data: value,
            });
            continue;
        }
        letters += crate::office::letters(&value);
        if !taken.0.borrow().contains(&node.id()) {
            let around = node.ancestors().take_while(|above| *above != root);
            let mut path: Vec<String> = around.map(|n| n.tag_name().name().to_owned()).collect();
            path.reverse();
            let notes = node.attributes().filter(|a| a.name() != "format");
            let notes = notes.map(|a| format!("{} {}", a.name(), a.value()));
            others.push(Other {
                path,
                notes: notes.collect(),
                value,
            });
        }
    }
    Some(Found {
        invoice,
        others,
        packed,
        letters,
    })
}

fn cii(s: &Taken, root: Node) -> Invoice {
    let context = "ExchangedDocumentContext|SpecifiedExchangedDocumentContext";
    let head = at(root, "ExchangedDocument|HeaderExchangedDocument").unwrap_or(root);
    let trade = "SupplyChainTradeTransaction|SpecifiedSupplyChainTradeTransaction";
    let trade = at(root, trade).unwrap_or(root);
    let agreement = "ApplicableHeaderTradeAgreement|ApplicableSupplyChainTradeAgreement";
    let agreement = at(trade, agreement).unwrap_or(trade);
    let settled = "ApplicableHeaderTradeSettlement|ApplicableSupplyChainTradeSettlement";
    let settled = at(trade, settled).unwrap_or(trade);
    let summed =
        "SpecifiedTradeSettlementHeaderMonetarySummation|SpecifiedTradeSettlementMonetarySummation";
    let summed = at(settled, summed).unwrap_or(settled);
    let party = |path: &str| {
        let Some(party) = at(agreement, path) else {
            return Party::default();
        };
        let lines = [
            "LineOne",
            "LineTwo",
            "LineThree",
            "PostcodeCode",
            "CityName",
        ];
        let lines = lines.map(|line| s.text(party, &format!("PostalTradeAddress/{line}")));
        let registered = all(party, "SpecifiedTaxRegistration/ID").into_iter();
        let mut registered = registered.filter(|id| id.attribute("schemeID") == Some("VA"));
        Party {
            name: s.field(party, "Name"),
            vat: registered.find_map(|id| s.take(id)).map(Stated::from),
            address: lines.into_iter().flatten().collect(),
            country: s.text(party, "PostalTradeAddress/CountryID"),
        }
    };
    let currency = s.text(settled, "InvoiceCurrencyCode");
    let tax = all(summed, "TaxTotalAmount");
    let line = |line: Node| {
        let detail = "SpecifiedLineTradeSettlement|SpecifiedSupplyChainTradeSettlement";
        let agreed = "SpecifiedLineTradeAgreement|SpecifiedSupplyChainTradeAgreement";
        let sent = "SpecifiedLineTradeDelivery|SpecifiedSupplyChainTradeDelivery";
        let sum = "SpecifiedTradeSettlementLineMonetarySummation|SpecifiedTradeSettlementMonetarySummation";
        let status = at(line, "AssociatedDocumentLineDocument/LineStatusReasonCode");
        let status = status.and_then(content);
        let quantity = at(line, &format!("{sent}/BilledQuantity"));
        let rate = "RateApplicablePercent|ApplicablePercent";
        Item {
            number: s.text(line, "AssociatedDocumentLineDocument/LineID"),
            name: s.field(line, "SpecifiedTradeProduct/Name"),
            quantity: quantity.and_then(|q| s.take(q)).map(Stated::from),
            unit: quantity.and_then(|q| q.attribute("unitCode").map(str::to_owned)),
            price: s.field(
                line,
                &format!("{agreed}/NetPriceProductTradePrice/ChargeAmount"),
            ),
            tax_rate: s.field(line, &format!("{detail}/ApplicableTradeTax/{rate}")),
            amount: s.field(line, &format!("{detail}/{sum}/LineTotalAmount")),
            uncounted: status.is_some_and(|status| status != "DETAIL"),
        }
    };
    let account = "SpecifiedTradeSettlementPaymentMeans/PayeePartyCreditorFinancialAccount";
    Invoice {
        syntax: "cii".into(),
        profile: s.text(
            root,
            &format!("{context}/GuidelineSpecifiedDocumentContextParameter/ID"),
        ),
        kind: s.text(head, "TypeCode"),
        number: s.field(head, "ID"),
        issued: s.field(head, "IssueDateTime/DateTimeString"),
        due: s.field(
            settled,
            "SpecifiedTradePaymentTerms/DueDateDateTime/DateTimeString",
        ),
        seller: party("SellerTradeParty"),
        buyer: party("BuyerTradeParty"),
        accounts: accounts(s, settled, &format!("{account}/IBANID|ProprietaryID")),
        lines: all(trade, "IncludedSupplyChainTradeLineItem")
            .into_iter()
            .map(line)
            .collect(),
        taxes: all(settled, "ApplicableTradeTax")
            .into_iter()
            .map(|tax| Tax {
                category: s.text(tax, "CategoryCode"),
                rate: s.field(tax, "RateApplicablePercent|ApplicablePercent"),
                basis: s.field(tax, "BasisAmount"),
                amount: s.field(tax, "CalculatedAmount"),
            })
            .collect(),
        totals: Totals {
            lines: s.field(summed, "LineTotalAmount"),
            allowances: s.field(summed, "AllowanceTotalAmount"),
            charges: s.field(summed, "ChargeTotalAmount"),
            net: s.field(summed, "TaxBasisTotalAmount"),
            tax: own(s, &tax, currency.as_deref()),
            gross: s.field(summed, "GrandTotalAmount"),
            prepaid: s.field(summed, "TotalPrepaidAmount"),
            rounding: s.field(summed, "RoundingAmount"),
            payable: s.field(summed, "DuePayableAmount"),
        },
        currency,
        ..Default::default()
    }
}

fn ubl(s: &Taken, root: Node) -> Invoice {
    let party = |path: &str| {
        let Some(party) = at(root, path) else {
            return Party::default();
        };
        let lines = [
            "StreetName",
            "AdditionalStreetName",
            "AddressLine/Line",
            "PostalZone",
            "CityName",
        ];
        let lines = lines.map(|line| s.text(party, &format!("PostalAddress/{line}")));
        let mut schemes = all(party, "PartyTaxScheme").into_iter();
        let vat = schemes
            .find(|scheme| at(*scheme, "TaxScheme/ID").and_then(content).as_deref() == Some("VAT"));
        Party {
            name: s
                .field(party, "PartyLegalEntity/RegistrationName")
                .or_else(|| s.field(party, "PartyName/Name")),
            vat: vat.and_then(|scheme| s.field(scheme, "CompanyID")),
            address: lines.into_iter().flatten().collect(),
            country: s.text(party, "PostalAddress/Country/IdentificationCode"),
        }
    };
    let currency = s.text(root, "DocumentCurrencyCode");
    let tax = all(root, "TaxTotal/TaxAmount");
    let line = |line: Node| {
        let quantity = at(line, "InvoicedQuantity|CreditedQuantity");
        Item {
            number: s.text(line, "ID"),
            name: s.field(line, "Item/Name"),
            quantity: quantity.and_then(|q| s.take(q)).map(Stated::from),
            unit: quantity.and_then(|q| q.attribute("unitCode").map(str::to_owned)),
            price: s.field(line, "Price/PriceAmount"),
            tax_rate: s.field(line, "Item/ClassifiedTaxCategory/Percent"),
            amount: s.field(line, "LineExtensionAmount"),
            uncounted: false,
        }
    };
    Invoice {
        syntax: "ubl".into(),
        profile: s.text(root, "CustomizationID"),
        kind: s.text(root, "InvoiceTypeCode|CreditNoteTypeCode"),
        number: s.field(root, "ID"),
        issued: s.field(root, "IssueDate"),
        due: s
            .field(root, "DueDate")
            .or_else(|| s.field(root, "PaymentMeans/PaymentDueDate")),
        seller: party("AccountingSupplierParty/Party"),
        buyer: party("AccountingCustomerParty/Party"),
        accounts: accounts(s, root, "PaymentMeans/PayeeFinancialAccount/ID"),
        lines: all(root, "InvoiceLine|CreditNoteLine")
            .into_iter()
            .map(line)
            .collect(),
        taxes: all(root, "TaxTotal/TaxSubtotal")
            .into_iter()
            .map(|tax| Tax {
                category: s.text(tax, "TaxCategory/ID"),
                rate: s.field(tax, "TaxCategory/Percent"),
                basis: s.field(tax, "TaxableAmount"),
                amount: s.field(tax, "TaxAmount"),
            })
            .collect(),
        totals: Totals {
            lines: s.field(root, "LegalMonetaryTotal/LineExtensionAmount"),
            allowances: s.field(root, "LegalMonetaryTotal/AllowanceTotalAmount"),
            charges: s.field(root, "LegalMonetaryTotal/ChargeTotalAmount"),
            net: s.field(root, "LegalMonetaryTotal/TaxExclusiveAmount"),
            tax: own(s, &tax, currency.as_deref()),
            gross: s.field(root, "LegalMonetaryTotal/TaxInclusiveAmount"),
            prepaid: s.field(root, "LegalMonetaryTotal/PrepaidAmount"),
            rounding: s.field(root, "LegalMonetaryTotal/PayableRoundingAmount"),
            payable: s.field(root, "LegalMonetaryTotal/PayableAmount"),
        },
        currency,
        ..Default::default()
    }
}

fn accounts(s: &Taken, node: Node, path: &str) -> Vec<Stated> {
    let mut found: Vec<Stated> = Vec::new();
    for account in all(node, path) {
        let known = content(account);
        if !found.iter().any(|a| Some(&a.value) == known.as_ref()) {
            found.extend(s.take(account).map(Stated::from));
        }
    }
    found
}

/// The tax can be stated a second time in the currency of the tax office.
fn own(s: &Taken, amounts: &[Node], currency: Option<&str>) -> Option<Stated> {
    let ours = |node: &&Node| {
        let named = node.attribute("currencyID");
        named.is_none() || named == currency
    };
    let node = amounts.iter().find(ours)?;
    s.take(*node).map(Stated::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_core::layout::{PageInput, Rect, Word};

    const CII: &str = r#"<rsm:CrossIndustryInvoice xmlns:rsm="r" xmlns:ram="a" xmlns:udt="u">
<rsm:ExchangedDocument><ram:ID>RE-2026/17</ram:ID><ram:TypeCode>380</ram:TypeCode>
<ram:IssueDateTime><udt:DateTimeString format="102">20260131</udt:DateTimeString></ram:IssueDateTime></rsm:ExchangedDocument>
<rsm:SupplyChainTradeTransaction>
<ram:IncludedSupplyChainTradeLineItem>
<ram:AssociatedDocumentLineDocument><ram:LineID>1</ram:LineID></ram:AssociatedDocumentLineDocument>
<ram:SpecifiedTradeProduct><ram:Name>Pumpe &amp; Motor</ram:Name></ram:SpecifiedTradeProduct>
<ram:SpecifiedLineTradeAgreement><ram:NetPriceProductTradePrice><ram:ChargeAmount>617.2800</ram:ChargeAmount></ram:NetPriceProductTradePrice></ram:SpecifiedLineTradeAgreement>
<ram:SpecifiedLineTradeDelivery><ram:BilledQuantity unitCode="C62">2.0000</ram:BilledQuantity></ram:SpecifiedLineTradeDelivery>
<ram:SpecifiedLineTradeSettlement><ram:SpecifiedTradeSettlementLineMonetarySummation><ram:LineTotalAmount>1234.56</ram:LineTotalAmount></ram:SpecifiedTradeSettlementLineMonetarySummation></ram:SpecifiedLineTradeSettlement>
</ram:IncludedSupplyChainTradeLineItem>
<ram:ApplicableHeaderTradeAgreement><ram:SellerTradeParty><ram:Name>Muster GmbH</ram:Name>
<ram:SpecifiedTaxRegistration><ram:ID schemeID="FC">12/3</ram:ID></ram:SpecifiedTaxRegistration>
<ram:SpecifiedTaxRegistration><ram:ID schemeID="VA">DE123456789</ram:ID></ram:SpecifiedTaxRegistration></ram:SellerTradeParty></ram:ApplicableHeaderTradeAgreement>
<ram:ApplicableHeaderTradeSettlement><ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>
<ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:LineTotalAmount>1234.56</ram:LineTotalAmount>
<ram:TaxBasisTotalAmount>1234.56</ram:TaxBasisTotalAmount><ram:TaxTotalAmount currencyID="USD">250.00</ram:TaxTotalAmount>
<ram:TaxTotalAmount currencyID="EUR">234.57</ram:TaxTotalAmount><ram:GrandTotalAmount>1469.13</ram:GrandTotalAmount>
<ram:DuePayableAmount>1469.13</ram:DuePayableAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation>
</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction></rsm:CrossIndustryInvoice>"#;

    fn page(rows: &[&[&str]]) -> PageInput {
        let words = rows.iter().enumerate().flat_map(|(line, row)| {
            row.iter().enumerate().map(move |(at, text)| {
                let bbox = Rect::new(
                    50.0 + 90.0 * at as f32,
                    50.0 + 20.0 * line as f32,
                    80.0,
                    10.0,
                );
                Word {
                    text: (*text).to_owned(),
                    bbox,
                    size: 10.0,
                    line: line as u32,
                    ..Default::default()
                }
            })
        });
        PageInput {
            number: 1,
            width: 595.0,
            height: 842.0,
            words: words.collect(),
            ..Default::default()
        }
    }

    #[test]
    fn invoice_data_is_found_on_the_page_and_a_changed_total_is_reported() {
        let sheet = |total: &'static str| {
            page(&[
                &["Muster", "GmbH", "Rechnung", "RE-2026/17", "31.01.2026"],
                &["Pumpe & Motor", "2", "617,28", "1.234,56"],
                &["Netto", "1.234,56"],
                &["USt.", "234,57"],
                &["Gesamt", total],
            ])
        };
        let mut invoice = read("factur-x.xml", CII.as_bytes()).unwrap().invoice;
        assert_eq!(invoice.compare(&[sheet("1.469,13 €")]), None);
        let place = |field: &Option<Stated>| {
            let bbox = field.as_ref().unwrap().bbox.unwrap();
            (bbox.x, bbox.y)
        };
        assert_eq!(place(&invoice.lines[0].amount), (320.0, 70.0));
        assert_eq!(place(&invoice.totals.net), (140.0, 90.0));
        assert_eq!(place(&invoice.issued), (410.0, 50.0));
        assert_eq!(invoice.totals.tax.as_ref().unwrap().value, "234.57");
        assert_eq!(invoice.seller.vat.as_ref().unwrap().value, "DE123456789");

        let reason = invoice.compare(&[sheet("1.649,13 €")]).unwrap();
        assert!(
            reason.contains("no page shows the total 1469.13"),
            "{reason}"
        );
        let wrong = CII.replace(
            "<ram:GrandTotalAmount>1469.13",
            "<ram:GrandTotalAmount>1479.13",
        );
        let mut invoice = read("factur-x.xml", wrong.as_bytes()).unwrap().invoice;
        let reason = invoice.compare(&[sheet("1.479,13 €")]).unwrap();
        assert!(
            reason.contains("the total in the data come to 1469.13"),
            "{reason}"
        );
        // Tax and total have changed places, and only the period has the date.
        let swapped = page(&[
            &["Muster", "GmbH", "Rechnung", "RE-2026/17"],
            &["Leistung", "31.01.2026", "bis", "28.02.2026"],
            &["Pumpe & Motor", "2", "617,28", "1.234,56"],
            &["Netto", "1.234,56"],
            &["USt.", "1.469,13"],
            &["Gesamtbetrag", "234,57"],
        ]);
        let mut invoice = read("factur-x.xml", CII.as_bytes()).unwrap().invoice;
        invoice.compare(&[swapped]).unwrap();
        let expected = [
            "page 1 shows 1.469,13 for the tax, the data have 234.57",
            "page 1 shows 234,57 for the total, the data have 1469.13",
        ];
        assert_eq!(invoice.differences, expected);
        assert_eq!(invoice.issued.unwrap().page, None);
        assert!(read("other.xml", b"<Invoice><ID>1</ID></Invoice>").is_none());
    }
}
