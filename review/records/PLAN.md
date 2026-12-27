# Record experiment, 27 December 2026

Base 184bbfd40ca446b1553e92e794cfe8e607291a2e, including the Studio work in PR 123. Run in a separate branch. Keep inputs, extracted filings, per-document predictions, checkpoints and private logs outside Git.

## Decision before scoring

Preserve every original cell, including duplicate headings, missing values, punctuation, spans, element and page identity, word indices and geometry where the parser provides them. Reject ambiguous structural identities. Numeric text is immutable. Interpret rows and headers separately. Any arithmetic finding is a prompt for inspection. Keep the standard parser, its model selection, and ordinary output unchanged for the first comparison.

Use the new role and header predictions for a read-only view. Hold promotion to automatic editing, database ingestion or publication. These would need independent field verification and human review of consequential disagreements. Make no claims of a change in leaderboard scores from a downstream view.

## Measurements

* Control and shifted cases from the December 27 sparse ledger set. This set informed earlier development. Repeat a projection of the TableXtract test with the duplicate literal header and a swapped annual pair. Check unchanged raw cells, distinct identities, signs, currency, unsupported numbers and the result of deliberately ambiguous swaps.
* New generated financial sheets with independent truth and reversed drawing order. Separate development and reserved layout families. Measure row, value, sign, unit context, header and section association, omissions and new errors.
* Unmodified table structures from annual filings paired with separately published spreadsheets. Use one filing for development. Reserve complete issuers and alternative templates. Report exact associations separately from extraction coverage. Preserve ambiguous or unmatchable cases in the accounting.
* A published BLS series with independently supplied HTML. Measure external transfer and preserve failures.
* DP-Bench Fast on both halves, old and candidate, with the archive comparison. No per-case inspection of even IDs. Audit records coverage separately. Exercise robustness on the six public PDF sets and preserve refusals. Keep ParseBench and model quality claims tied to their previous binaries.
* Time and resource measurements are local diagnostics. Record hardware, execution mode and any skipped or failed checks.

Freeze code and scoring before seeing reserved results. Use one-pass aggregate evaluation for the external sets. Any follow-up fix informed by those results needs a new untouched sample before claiming independent gains.
