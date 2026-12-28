# Optional ledger observations

Scope. The experiment runs `records --check-bands` over saved PDF layouts. A link identifies a row label, a column heading and one amount by their page-local word indices. A comma, sign or header that comes from a word outside the source table is ineligible. The underlying parse, original cells, primary record contents, ordinary extraction scores and OCR behavior receive no change from this experiment.

## Method

The earlier checker could merge two amount columns when one vertical rule finished early. An independent cross-check could then produce the wrong heading even with a readable page. The candidate carries a divider down through a closed frame when it crosses the heading and the body supports the same separation. A distinct body divider vetoes extension. Every numeric strip needs at least two right-aligned values. A lone ambiguous amount crossing two amount strips can remain unresolved. A competing nearby amount cancels that interpretation. The checker groups two-line labels in separately ruled rows with an amount at the row's label midpoint. An open-sided ledger needs three aligned horizontal rules, continuous interior dividers and tightly aligned columns. Stacked numeric headings have equal line counts. A separate line across the numeric area causes trailing figures to remain unresolved. These readings receive `band_extended_rules`, `band_wrapped` and `band_open_frame` review tags as applicable. Overlaps, missing pieces, irregular spacing and insufficient support can leave no observation at all. The 8,000,000 page scan budget, 65,536 table-word cap and maximum of 32 strips limit work.

The generator varies layout, drawing order, sparse empty cells, repeated strings, typeface, width, stub width, amount columns and signs. The reserved templates use distinct headings and labels, 2 to 4 measures and parenthesized values. Families share the same generator. Variants reuse base rows. This is a correlated transfer check. All groups remain in the denominator, including undetected tables. Positions, original text and baseline identify the intended printed words. Each link must match every label and header ID in order, plus the amount ID. Output counts use multiset intersections. Wrong includes every unmatched proposal. Unsafe counts a prohibited amount that receives a link. A page requires every exact link, all required unresolved amounts and zero extras. Silence receives no explicit abstention credit. The evaluator checks original cell contents, layout and source digests, table coverage, emitted link and unresolved word membership, parser receipt and duplicate/conflicting amount uses. Label-only groups are outside the target metric.

I wrote the transfer plan before development runs and extended it for open frames using the existing public pages as development evidence. A supplemental generator error initially suppressed interior rules on open frames. I corrected it during development before opening either reserved set. The core 81 reserved pages stayed unchanged. I locked source, scorer and answer hashes before scoring any reserved page. I saw aggregate reserved results by condition. Avoid future tuning on either reserved set.

## Results

Backend for the figures below was baseline CLI `8c8361436de8a1b86b626e74dbb9641ab8e7bc81` against its isolated Rust record reader with the proposed band files. Both read the same saved native layouts. Only the optional band was scored. Page observations are counts of nonempty bands. All four groups produced at most one per page. Correct and wrong counts refer to links. Zero duplicate or conflicting uses of an amount across all groups, both builds.

|Group|Pages|Tables detected on|Eligible links|Before correct|Before wrong|After correct|After wrong|Before complete|After complete|Required holds|Explicit holds after|
|:--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
|dev|36|36|392|35|56|218|0|2|17|60|4|
|sides, development|16|16|146|0|0|123|0|0|10|54|4|
|reserved|81|79|806|153|102|556|0|7|51|125|13|
|opens, reserved|36|36|300|0|0|287|0|0|26|112|9|
|reserved total|117|115|1106|153|102|843|0|7|77|237|22|

On reserved pages the new reader gained 694 correct links and lost four previously correct links on the crossing controls. It missed 263 eligible links. The prior reader linked nine restricted amounts and explicitly marked none unresolved. The candidate linked zero restricted amounts, explicitly declined 22, and left 215 on silent pages. All 77 observed pages met the full criterion in this sample. The remaining 40 pages had no band. The parser sometimes detached headings from tables during development. The membership constraint excludes such cases. No individual reserved outputs were inspected to diagnose misses.

|Reserved condition|Needed|Before correct|Before wrong|Gained|Lost|After correct|Complete of 9|Held required|Held explicit|
|:--|--:|--:|--:|--:|--:|--:|--:|--:|--:|
|ambiguous|0|0|0|0|0|0|0|107|0|
|crossing|94|24|79|66|4|86|8|9|8|
|header|103|0|0|79|0|79|7|0|0|
|intact|103|79|0|0|0|79|7|0|0|
|interior|103|19|23|23|0|42|4|0|0|
|offset|94|0|0|48|0|48|5|9|5|
|segments|103|0|0|77|0|77|7|0|0|
|stub|103|31|0|11|0|42|4|0|0|
|wrap|103|0|0|103|0|103|9|0|0|
|open|103|0|0|103|0|103|9|0|0|
|stack|103|0|0|90|0|90|8|0|0|
|stacked_total|94|0|0|94|0|94|9|9|9|
|unframed|0|0|0|0|0|0|0|103|0|

Earlier synthetic regression controls. The 48-page sparse comparison returned identical aggregate JSON. Grid and unruled body controls each retained 110/110 links across 12 pages. Shifted and orphan controls retained 97 and 94 proposals with 12 disagreement tables per group. These two controls have no exact reference. The previous sparse challenge retained 374/374 exact and all 18 required unresolved on 30 primary pages. Interrupted dividers increased from 8 to 41/41 across three pages. Three ambiguous unruled wrap pages received zero observations and zero explicit unresolved among 40 restricted amounts. Only one of those pages had a detected table.

## Additional fault probes and final safety change

After locking the four groups above, a second synthetic generator tested closed, partial, open, late-starting and too-short dividers. Two fonts and five fault types produced 50 development pages. The fault types are two numbers in a slot, a value straddling two strips, a value between rows, an inconsistent extra divider in the body and a horizontal line under the numeric area with figures below it at the baseline of a separate label. The numeric control figures in these first probes are arbitrary. The initial candidate linked eight restricted values on the closed and partial footer controls. Four came from the intact path in the old implementation. Four came from the extension. I generalized the existing footer guard to every frame and vetoed conflicting body dividers even on a closed frame. I locked the change before running a second set of 50 pages with altered geometry and two extra rows. The shifted set also reproduced the eight unsafe proposals from the first candidate. The final algorithm produced zero unsafe proposals on both sets. A separate ten-page group generated paired debit and credit details and printed their exact sums under the same rule, with another spacing and frame geometry. The header and body controls are synthetic variations. They share a design.

|Set|Pages|Needed|Before correct|Before wrong|After correct|After wrong|Gained|Lost|Before complete|After complete|
|:--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
|guard|50|460|74|286|144|0|90|20|6|16|
|shift|50|560|90|346|176|0|110|24|6|16|
|balanced|10|100|20|64|60|0|40|0|0|6|

Every page in the three extra sets contained a detected table. In guard and shift, each with 60 restricted amounts, the baseline linked 10 and explicitly withheld 36. The final reader linked zero and explicitly withheld 24. Its remaining 36 restricted amounts in each set were on silent pages. Conflicting body dividers account for the 20 and 24 previously correct links lost. For balanced, the baseline linked four of 20 restricted amounts. The final reader linked zero. Each explicitly marked 12 unresolved. No duplicate or conflicting uses of an amount occurred in any set.

The guard and shift generators now live in the same Python utility with the original scorer. They regenerate all 100 original probe PDFs byte for byte. All four earlier summary files remained byte-identical in reruns after the safety change. Those reruns constitute regression evidence. The standalone Rust test covers a heading-only vertical rule, the numeric-only footer and a conflicting body separator. The candidate was checked using an isolated record module. Final executable verification belongs to the integrating build.

## Public diagnostic

The public comparison pages were familiar. They contain two publications. I checked the proposed links against the printed NIOS rows visually. The private answer key was unavailable. The excerpted NIOS trial balances are teaching examples. The SSS trial balance has a borderless body. Counts refer to optional evidence. The primary tables retain their original associations.

|Page|Target amounts|Before links|After links|Unresolved|Unpaired labels|Linked Dr. and Cr. sums, each|
|:--|--:|--:|--:|--:|--:|--:|
|NIOS 8|10|0|10|2|0|211500|
|NIOS 16|8|0|8|2|1|100000|
|NIOS 18|17|0|0|0|0|0|
|NIOS 20|16|0|16|2|1|157300|
|SSS 5 and 6|unscored|0|0|0|0|0|

The 34 proposed links agree with printed row placement on three pages. Six printed totals stay unresolved. The empty Commission line on page 16 and the Suspense line beside totals on page 20 remain unpaired. On page 20 the printed 1000 shares the Building row. Accounting intent remains a review question. Page 18 has an intruding note and incomplete lower frame. Neither SSS page has the required boundaries. Reconciled sums can hide row transpositions. A production decision needs separate labels and new external examples covering rule quality, mixed typography, wrapped labels, statements spanning pages, split signs and incomplete tables. These checks cover digitally generated native text. Scans, speed, language transfer and competing engines require separate evaluations.

## Repeat

Use Python 3.12.16, ReportLab 4.4.10, zlib 1.4, blake3 1.0.12 and PyMuPDF 1.26.6 for public page copying. The original parser used PDFium 8066 with one job. Use a fresh scratch directory outside Git, absolute paths for REPO, BASE (the baseline executable), APP (the candidate executable) and PDFIUM (libpdfium.so). The public page-preparation helper lives in the referenced comparison branch. The local cache can contain the pinned original PDFs under nios.pdf and sss.pdf, or the script will download them. Keep source files and individual outputs private.

```sh
set -eu
umask 077
B="$REPO/tools/bench"
parse_group() {
    "$BASE" --library "$PWD/library" parse "$PWD/$1/pdfs" -o "$PWD/$1/layouts" \
      --pdfium "$PDFIUM" --create-output --words --furniture --jobs 1 --json > "$1/parse.jsonl"
}
for p in dev sides reserved opens guard shift balanced
do
    python3 "$B/record_band_transfer.py" "$p" "$p"
    parse_group "$p"
    python3 "$B/record_band_transfer.py" "$p" "$p" --pair "$BASE" "$APP" > "$p-final.json"
done

git -C "$REPO" show 170a36888c69ea1ef6dc8d1dca236c129010d4ad:tools/bench/comparison/public_ledgers.py > public_ledgers.py
python3 public_ledgers.py --prepare public/pdfs --cache "$PWD/cache"
parse_group public
python3 - "$BASE" "$APP" <<'PY'
import pathlib,json,subprocess,sys
from blake3 import blake3
folder=pathlib.Path('public/layouts')
for s in (folder/'librarian-parse.jsonl').read_text().splitlines():
 event=json.loads(s)
 key=event["name"]
 receipt=event["result"]
 assert event['status']=='parsed' and receipt['attempts']==1 and not receipt.get('note')
 path=folder/(key+'.layout.json')
 data=path.read_bytes()
 assert blake3(data).hexdigest()==receipt['layout_blake3']
 page=json.loads(data)
 assert blake3(pathlib.Path('public/pdfs', key+'.pdf').read_bytes()).hexdigest()==page["source_blake3"]
 words=page['pages'][0]['words']
 for exe in sys.argv[1:]:
  r=json.loads(subprocess.check_output([exe,'records',str(path),'--expect-layout',receipt['layout_blake3'],'--check-bands']))
  bands=[t['band'] for t in r['tables'] if t.get('band')]
  links=[l for b in bands for l in b['links']]
  amounts=[(words[l['header'][0]]['text'],int(words[l['amount']]['text'].replace(',','')))for l in links]
  print(key,exe,len(bands),len(links),sum(len(b['unresolved']) for b in bands),sum(len(b['unpaired_labels'])for b in bands),
    tuple(sum(n for k,n in amounts if k==side)for side in ('Dr.','Cr.')))
PY
```

The public summary prints page name, executable, observed bands, linked amounts, unresolved amounts, unpaired labels and debit and credit sums. Visual verification requires separate review of the printed source.

First four groups at initial lock. The script later gained three additional groups. The frame handling later gained the fault guards described above.

```
5c61160723d37a65012ebba839ae592cf3bcf14a64b511c3a0568c307720c96b  PLAN
f29215e424d827078f249d7423a9a5e14a59656ae85bd144697ed5ce276f0442  script.py
5fae5e375241ed7c5971d658cb902c5de136f8b6aaed0397964b4f9a214cfed3  records/bands.rs
36fd646e724481cadb4a22722a73cd22c81d3ac92bed0ff980b9216f7404fde5  records/bands/frame.rs
3e621dbf30603c4085f7192f85861555a010c1d9c909bc1d364cd9f25c54bcee  dev/truth.json
9ca67da79a8fba75a376c7a502e4aeccd67899258aac1b24507effd8eeaae0df  reserved/truth.json
aad6a9977e465e3773ef551c22abecbcfb0ad705937c7186f034fe2dc0439407  sides/truth.json
2968c8106958399894f520ef04220f220f367b0c8307f283ff8b2cec8e0c9510  opens/truth.json
```

The freeze B source and final truth SHA-256 hashes follow. script.py is tools/bench/record_band_transfer.py. The two Rust paths are relative to crates/librarian-core/src. See [the relation audit](RELATIONS.md) for subsequent changes.

```
fff014219725d3e30fc6a9c0f8f15c8ff4832b145b554d96fa3f14cb8fff54e5  script.py
f1db605c0b403ea4462cdf25335e8feafe0ba36996111aa9ab316866b0411382  records/bands.rs
28934f5fd3e3e51c149e3552c78d4364669e47e7d4d9f72daeaac7df5ea73160  records/bands/frame.rs
3e621dbf30603c4085f7192f85861555a010c1d9c909bc1d364cd9f25c54bcee  dev/truth.json
aad6a9977e465e3773ef551c22abecbcfb0ad705937c7186f034fe2dc0439407  sides/truth.json
9ca67da79a8fba75a376c7a502e4aeccd67899258aac1b24507effd8eeaae0df  reserved/truth.json
2968c8106958399894f520ef04220f220f367b0c8307f283ff8b2cec8e0c9510  opens/truth.json
bd94b06e3c1fce255989fde27f8c185200f042f4c1732ac38ba1f8c95d68e7fe  guard/truth.json
4fb3cd21abe18afa7743696c41988cd37eb2d0f222263e673c5f6c574addfe9f  shift/truth.json
344bfa124952b33f31b42f7eba4af35f03c25b5f1665ec436d4a8b8ef733067e  balanced/truth.json
```

## Build replay

All seven paired scoring JSON files matched exactly when the optimized baseline and C CLIs replaced the baseline debug CLI and isolated reader. The six public page summaries also matched apart from executable paths. SHA-256 digests for the baseline and C were `7fc5061edc3cd6dafd37afe1abe0147e2ed13255a3b554e9f6c4dc4cd3d036eb` and `1cc66f7458d64e9c248930ec6ca162318f58fa3f4381fbfe06acb2299096eb64`. Re-parsing every source PDF with each optimized CLI and checking each receipt gave 285 matching semantic layout JSONs on each pass after removing summary.source and summary.timing_ms. The baseline and candidate use the same native parser. These observations establish reproducibility in this environment.

One post hoc metamorphic check used the 102 dev, sides and guard layouts. It shuffled the raw rules, translated geometry and translated plus scaled geometry by 2 on separate runs. All 102 optional band objects matched under each transform, including 43 with emitted observations. This transformed saved geometry directly. The original source digest was preserved as input metadata for the temporary checks, and generated probe layouts were never represented as actual re-parses.
