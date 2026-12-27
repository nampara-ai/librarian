# Financial records trial 2

27 December 2026. This work extends the optional read-only `records` operation and portable `table_records` action on the experimental branch. It preserves the ordinary parser, model configuration, Studio editing and original cells. [Invocation](../README.md#try-it) and [output contract](../../../docs/PARSING_FOUNDATION.md#34-table-records).

## What changed

One top-left title can span two rows while the adjacent duration spans three columns. The dates sit underneath. Losing that relationship can leave a whole worksheet of correctly copied values with no dates attached. The reader checks the geometry of the merged corner, the continuity of the dates and the presence of numeric body rows. An inferred heading keeps its exact cell addresses. This one rule accounted for the largest workbook improvement.

For annual statements with title lines, currency notes and stacked dates the reader uses the body columns to check period headings. It preserves caption cells and printed units. Repeated child labels can establish sections, including schedules that cross an intermediate total. A partially inferred section can turn two identically named rows into a single apparent match. Two wrong-row substitutions exposed that failure. The reader now checks for an unresolved sibling before making that assignment. Signed amounts carry contributing cells. Signs near an uncertain boundary can trigger abstention.

A native PDF has another source of evidence. The optional `--check-bands` pass can examine actual word positions and horizontal rules even when a grid has open sides or an interrupted line. Each proposed amount identifies the ordinary cell and compares its source words with those of the ordinary label and heading. A caller can distinguish agreement, disagreement and incomplete evidence. The ordinary table stays intact. The operation bounds the total work before examining tables and reuses line ordering on a crowded page.

## Results and limits

* [Excel](WORKBOOKS.md). In 90 annual workbooks, 86 contributed eligible cells. A strict positional check including repeated labels rose from 37,595 to 104,417 of 112,529 selected occurrences. All 86 improved. An additional 18 workbooks rose from 6,452 to 21,411 of 23,897. The two groups use a common reporting convention. The worksheets were familiar through the HTML experiments. Neither exercise estimates performance on arbitrary workbooks.
* [SEC HTML](FILINGS.md). A fixed release recovered 39,165 of 40,978 selected logical fields on supplied regions. Our prior reader matched 32,806 and TableXtract matched 37,010. The pooled score includes development groups. The separate 2022 first use gave 9,998 of 10,413 versus 8,571 for TableXtract. It favored the peer at six companies, Librarian at five, with four ties. The descriptive issuer interval crosses zero. See [method](METHOD.md) and [first results](data/first-readings.json).
* [Explicit numeric support](data/delivery-e.json). Requiring a unique printed key, exact physical position, declared label, signed decimal and source parts gave 38,684 matches, up from 29,930. Fifty former matches were lost. All 90 complete filings remained routed for human review.
* [PDF geometry](BAND_TRANSFER.md). On 117 synthetic pages outside initial development the optional reader went from 153 correct links and 102 incorrect to 843 correct and zero incorrect, out of 1,106 eligible. It missed 263, lost four formerly correct links and explicitly reported 22 of 237 prohibited cases. It stayed silent on the other 215. Public controls covered 34 of 51 NIOS detail placements. Two borderless SSS controls had no links.
* [Relation audit](RELATIONS.md). Of 1,564 links over 279 synthetic pages, 1,037 agreed with the ordinary association, 58 conflicted and 469 had incomplete ordinary evidence. The checker missed 98 of 156 wrong ordinary associations. A silent checker provides no assurance. These readings are suitable for prioritizing review. Automated resolution remains untested.
* [Pressure tests](PRESSURE.md), [bounded work](SPEED.md) and [release validation](VALIDATION.md) cover sign hazards, remaining failures, timings, compatibility and parser controls. Calendar-shaped headings can contain impossible dates. Compact dates can produce decimal proposals. Some apparent totals trigger inappropriate checks. The initial mixed-grid test failed on a compacted layout.

## Integration considerations

The review interface can show both pieces of source evidence on a disagreement, and retain an explicit unknown state for unresolved cells. Treat the printed unit, dates and formula status as review inputs. Preserve repeated rows through the entire lookup. Filtering away a row without a figure can make another row look unique. A matching arithmetic total alone cannot detect two rows exchanging amounts.

[Claude's development experiment](https://github.com/nampara-ai/librarian/blob/58d606eb6cb66447e501c0e3fc31e62a0c393493/review/frontier/README.md) compares two candidate table readings on 211 ParseBench development pages. The reported 0.897 perfect-selector result assumes knowledge of the correct answer. This branch provides localized evidence of disagreement. No selection model, ParseBench score increase, scan-quality change or new comparison with a live vendor service is claimed. The [Studio work](https://github.com/nampara-ai/librarian/commit/e1fe2748d031877079a4cb848b5b1caab4f13ef2) and [drawing experiments](https://github.com/nampara-ai/librarian/commit/c6ccbca310e22ac4fe46021357eac64572809160) remain separate.

## Freeze history

The [plan](PLAN.md) preceded the changes. The stages used isolated Rust readers for rapid experiments and retained executable hashes. Some subsequent commits include packaging, tests or equivalent lint cleanups. Release equivalence is checked by observation. Benchmark input digests, issuer lists and external version pins live in [the harnesses](../../../tools/bench). The production changes are in [records](../../../crates/librarian-core/src/records).

| Stage | Source | First use |
| --- | --- | --- |
| Base | [4c75772](https://github.com/nampara-ai/librarian/commit/4c75772dcd78464e5463f24f9dcbc68f4c27d908) | Prior branch |
| A | [9b8034c](https://github.com/nampara-ai/librarian/commit/9b8034c468a20ab5a44a7e07a293a55170d9c3d7) | Fir |
| B | [e9d8f98](https://github.com/nampara-ai/librarian/commit/e9d8f9802ff64bae2e8665184ae5912859749ad2) | Larch |
| C | [80d8bf1](https://github.com/nampara-ai/librarian/commit/80d8bf1d6992216bbce3542621b43471e55f905e) | Spruce and Thousand |
| D | [32e1f24](https://github.com/nampara-ai/librarian/commit/32e1f247f455e303d7c6cb8caaf754d2398e7e1d) | Retro |
| E | [657cc81](https://github.com/nampara-ai/librarian/commit/657cc817fc615fab75eb37e2017269daed0146b4) | Archive, subsequent regression inventory |
| F | [d8ca907](https://github.com/nampara-ai/librarian/commit/d8ca90704028d9589c4b8fd4829e9e8f0c0e9e1e) | Merged calendar corner and workbook controls |
