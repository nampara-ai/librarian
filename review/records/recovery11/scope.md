# FB-03. Establishing the owner of a monetary value

[Scope](../../../tools/bench/forensic_recovery11/scope.py) has two independent operations. `attach` fills blank schedule metadata when a single local table has native caption and annual evidence. It preserves previously established metadata, every amount and all review flags. It can recover a wrapped statement name. It withholds a common unit when the declaration makes an exception for shares.

The optional `lookup(doc, idx, label, issuer=..., unit=..., row_address=...)` requires a verified index and the complete printed entity. It checks a local annual heading, the declared scale, supporting word identifiers and each returned period. The scale argument is a word such as thousands. A plain dollar sign cannot establish an ISO currency. Caller-supplied documents and serialized indices still require ordinary source and projection verification. This experiment adds an eligibility check to the research lookup.

## First use on filing11

The [frozen API](scope-first.json) was applied to the exact [indexed answers](lookup.json) on previously ungraded families. The initial projection and original lookup each contain all 648 marked signed values. Each strict query used the registered name, scale and address selected from the printed label and its rectangle. Of 248 registered queries, 178 qualified and 70 were withheld. No amounts were changed.

| Schedule | Qualified rows | Qualified amounts | Cause of holds |
| --- | ---: | ---: | --- |
| Alliant | 30/30 | 87/87 | |
| WEC | 43/43 | 112/112 | |
| Old National consolidated | 47/47 | 134/134 | |
| Old National parent | 0/22 | 0/57 | Parent qualifier excluded by the original grammar |
| Empire State, two pages | 58/58 | 139/139 | |
| MP Materials | 0/48 | 0/119 | Physical header reads “(U.S. dollars in thousands)” and the unit field retains “dollars in thousands)” |
| Total | 178/248 | 472/648 | 176 withheld |

The [separate development variant](../../../tools/bench/forensic_recovery11/scope_extra.py) calls the initial API and independently checks two additional cases. A single terminal parent qualifier must match the entire requested name. It requires a corresponding cash flow statement and rejects a parent heading paired with a consolidated statement. An explicit US dollar declaration requires native country words matching the entire printed period stub. The exact remaining unit tokens must be present in the original metadata. The proof carries the country words and year identifiers separately. The caller's source and original index remain unchanged.

[Development replay](scope-extra.json) accepted all 248 queries and all 648 values. This includes 57 parent amounts and 119 with explicit US dollars. All 25 directed challenges were withheld. The parent and consolidated declarations were exchanged at lookup, a conflicting schedule type was supplied, nested or subgroup qualifiers were introduced, and country evidence was damaged in the source or the index. The first decision remains 472/648. The new predicates were developed on these two exposed headers. Independent replication remains open.

## Existing reports and controls

[Full-report controls](scope-trial.json) use three previously available publisher reports. Development inspected unmarked pages to locate missing captions. Across 634 pages the original checked indices contained 1,221 addressed rows. Every row stayed identical. The following results concern the targeted pages.

* Johnson & Johnson page 51 splits a combined issuer and statement heading across two lines. Strict coverage of the three selected lines rose from zero to nine amounts. Poppler confirmed the printed lines and all three earnings plus other comprehensive income identities closed. Seven damaged metadata cases and two requests with incorrect scope were refused.
* Wheels Up page 85 contains two identically worded Basic and Diluted rows. The first reports per-share loss and the second reports weighted-average shares outstanding. Recovery attached the issuer. All six amounts stayed available through explicit row addresses. The strict monetary query withheld them and also withheld three ordinary revenue values on this mixed sheet.
* Urban Edge pages 55 and 60 contain identical tax payment lines. Neither page declares the company locally. The six addressed figures remained available. Each of the two proposed company names on each page was refused.

[The earlier keyed panels](scope-queries.json) use FB-02 selection followed by the standalone attachment. The optional strict API accepted 513/520 main queries and 1,407/1,428 marked amounts. It withheld seven valid lines containing the word rate, comprising five exchange effects and two tax adjustments. The two-company scale sample scored 6/6 with the attachment. The four-company sample scored 6/12 on the strict policy. TE Connectivity prints several distinct fiscal dates and Huntington Ingalls has a dollar-symbol unit form. Neither loss affected ordinary extraction. The 38 wrong-issuer or wrong-scale calls include pages already withheld by the strict policy. All these earlier panels are exposed.

## Reproduction

Use the repository root and the [FB-02 prerequisites](../receipts/README.md). The three whole-report roots use [the previous full-filing protocol](../witness/README.md) with finalpages, dots9 and receipts10. The command accepts cached gzip layouts or their original JSON files. Supply the source-verified private filing11 work folder, native layouts and exported indices from the first registered run. A fresh extraction requires its own matching baseline receipt because native layout IDs include timings and paths.

```bash
set -eu
F=tools/bench/forensic_recovery11
D=review/records/recovery11
python -B "$F/scope_first.py" "$WORK" "$LAYOUTS" "$INDICES" "$D/lookup.json"
python -B "$F/scope_extra_trial.py" "$WORK" "$LAYOUTS" "$INDICES" "$D/scope-first.json"
python -B "$F/scope_trial.py" "$FINALPAGES" "$DOTS9" "$RECEIPTS10"
python -B "$F/scope_queries.py" receipts10="$P1"="$N1" receiptconfirm="$P2"="$N2" receiptlast="$P3"="$N3" receiptscale="$P4"="$N4" receiptguard="$P5"="$N5"
```

The P and N directories are the prepared and native folders for the corresponding previous panel. All claims here concern Python research lookups over native layouts. An exact printed name is evidence of local scope. Corporate identity validation, cross-page title inheritance and broad multilingual coverage remain separate questions.
