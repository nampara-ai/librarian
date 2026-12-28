# Blind comparative cash flow transfer

The preparer selected one native page per issuer using publisher PDFs and two independent transcriptions. All corporate documents came from investor relations CDNs. The acquisition batch contained 22 URLs. One file exceeded the 12 MB limit, one HTTP request failed, and 20 reports were retrieved. Fourteen met the existing [reference contract](../forensic_final/PROTOCOL.md). Six require a separate extended reference for empty cells, vertically staggered words, leading decimals or longer dates. Retain the entire primary inventory. Freeze the readers, arbitration policy and reference before opening results.

| ID | Issuer | Physical page | Eligible assignments | Negative |
|---|---|---:|---:|---:|
| k000 | International Paper | 69 | 86 | 35 |
| k001 | Cushman & Wakefield | 57 | 118 | 52 |
| k002 | AppLovin | 61 | 95 | 44 |
| k003 | Amazon | 47 | 85 | 43 |
| k004 | Restaurant Brands International | 63 | 121 | 54 |
| k005 | Motorcar Parts of America | 68 | 163 | 61 |
| k006 | Baxter International | 64 | 110 | 51 |
| k007 | Arista Networks | 76 | 80 | 35 |
| k008 | Southern Company | 64 | 98 | 51 |
| k009 | United Fire Group | 69 | 106 | 43 |
| k010 | American Express | 113 | 88 | 38 |
| k011 | General Dynamics | 55 | 64 | 31 |
| k012 | Trinity Industries | 59 | 123 | 59 |
| k013 | Smurfit Westrock | 74 | 93 | 49 |

The [manifest](inputs.json) pins source URLs, SHA-256 digests, physical pages, comparative years in printed order, cuts, five manually identified wrapped accounts and the full private key digest. Amazon prints 2023 through 2025 in ascending order. The other pages use descending years. Southern Company continues on the next page. The Baxter answer range ends at the main total, above a footnote reconciliation with separate columns. The reader still receives each whole page.

The same PyMuPDF and Poppler procedure as the earlier fiscal test checks all 531 monetary rows. Every extracted page must preserve original transcription, boxes and grayscale pixels. The 1,469 printed amounts include 39 under repeated normalized account names. Score 1,430 unique eligible amounts, including 646 negatives. Count all 124 unique dash slots, unsupported claims and emissions outside scored keys separately. The [issuer scoring rules](../forensic_issuers/PROTOCOL.md) require one correct signed value per eligible account and reporting year. Report the physical evidence endpoint and polarity diagnostics alongside exact. The verifier runs an ideal projection and deliberate duplicate, sign and period mutations.

The [overlap screen](overlap.json) found zero exact matches by file digest, normalized word multiset and grayscale thumbnail against 200 DP-Bench files, 1,010 ParseBench files and 143 earlier finance files. Financial statement templates may recur. The convenience sample supports limited conclusions about comparative native schedules and covers no OCR.

## Replay

Use the [previous setup](../forensic_final/PROTOCOL.md) with Python 3.12, PyMuPDF 1.26.6, blake3 1.0.12, Poppler 25.03 and curl. The history directories hold the earlier finance PDF inputs. Keep originals, extracted pages, keys and projections in private working directories. Generate each arm from the same native layouts.

```sh
umask 077
F=tools/bench/arb_fiscal
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD"
python -B "$F/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
