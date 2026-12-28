# Test of page-wide financial review

The [original warning audit](../../../tools/bench/record_challenge/REVIEW.md) identified 108 conflicts in six related renderings. It motivated a new synthetic experiment on the same parser. Keep the original results as development evidence. Freeze both dispositions before opening the new results. Compare the same extractions under both policies, independently on the combined baseline and guarded reader.

* Table disposition holds all figures for a table if its own review list is nonempty.
* Page disposition holds every figure on any page containing a table with a nonempty review list.

Use the existing [audit](../../../tools/bench/record_challenge/review_audit.py), SHA-256 61e4f7512086b90735eb32e00a6b452b2dde0e98f0a681bbd5b3fcf2b0c1468a. For this one-page protocol, counts released by the page disposition are in no_warning_on_page. Table disposition also releases sibling_only. The incremental review burden is the entire sibling_only group. Count correct targets held, wrong owners and values intercepted, incomplete evidence held, and the remaining errors released. Report omissions separately for both dispositions. If figures are untraceable, claims overlap, or totals fail to reconcile, flag the discrepancy and withhold any precision estimate.

Measure the cost in correctly supported targets and the benefit in intercepted errors. A perfect release score with zero released records is undefined. Warnings cannot recreate omitted tables or certify the source. Treat agreement on repeated page designs as related observations. The new evidence is limited to this generator. Keep this a research policy simulation with no product changes.
