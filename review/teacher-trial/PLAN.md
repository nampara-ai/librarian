# Source checks and teacher trial

The DP and ParseBench matrix uses engine tree `2e9119a33adb275392cdba1d5d7dff9beab227e0`. The baseline is `9cf08872`. The candidate includes Claude's table reader from `8ce6c66e` with source and placement checks. Keep the previous scorecard and archive intact.

## Decision rules

* No inspection of public held-out examples and no training on DP-Bench, ParseBench, either ICDAR split, the inventory controls or the legal exhibits. No thresholds selected from results. Prior tuning on public development splits limits claims of generalization.
* Run the same Fast and Selective commands on baseline and candidate. Compare output hashes, accounting and scores. Measure Selective with all structure models separately. Never splice category wins into one profile. Runtime comparisons on this shared machine are descriptive.
* Compare the published Agentic Markdown with Librarian through the same frozen local ParseBench v1 adapter if document identities pass. Keep this local experiment separate from current leaderboard results.
* Train one depth-limited tree on the 24 synthetic financial ledgers. Keep a LightOnOCR pseudo-label only when the Rust replay accounts for every word and the emitted cell matrix exactly matches the independent generator, ignoring whitespace and Unicode compatibility differences. Count rejected attempts. Never fill failures from the reference. Use a depth limit of three, a minimum leaf size of twelve, fixed seed seven and the four specified horizontal gap scales.
* Freeze the serialized student before scoring the 16 inventory forms, 48 legal cost exhibits, or either ICDAR sample. Include every synthetic table in whole-table accuracy. Evaluate adjacent word decisions on unambiguous same-row pairs. Count ambiguous or unavailable assignments, missing native predictions, false alerts and unscorable alerts. Include an explicit one-em whitespace baseline and performance on the same native-covered subset. The diagnostic is distinct from an official table score.
* Retain the student as a research tool. It cannot change extracted data. Require external validation for automatic corrections, including native and degraded multilingual scans, numerical placement, uncertainty and independent review.
* Run the robustness sweep of section 7.4 on a fresh collection. Record explicit refusals, crashes, worker stops, timeouts and accounting failures. Treat any silent changed amount as a release blocker.

## Frozen SHA-256 values before evaluation

| Item | SHA-256 |
| --- | --- |
| Training and evaluation code | ba9cd89d35ebe6101d8d7b77c0952cd9016d99e9d2a7dd9496a763d2ab6fee5d |
| Ledger and inventory generator | 7506b25370c3e15c7d45bae18ba2af252343c55571a78e9db8e7fcd23dddc9de |
| Independent exhibit generator | 411d2af2af388e490dae4a5f15c9095a8b49a40c65001eaa61f2a774901ac469 |
| Locked PDF / JSON manifest | afe2cdebe71370c87603ba829e632ef67bca95da4c9abe8df0f699d1040cc50f |

## Change recorded before student evaluation

The placement stress test on the 24 training controls exposed same-column numeric row reversals and two figures combined across a gutter. Those conditions produced 48 incorrect adoptions in 168 replays. We added two geometry vetoes and kept the same test. The resulting engine tree `a691e3c26e2fa7a7023ed1e6aba5a9442e87b414` is frozen for the student. Both checks live exclusively in the optional careful placement path. Fast, Selective and all-structure scoring do not call it. Use the same guard on the blind exhibit replay. Also compare the original and 150 dpi grayscale versions of all 48 exhibits with and without structure models. These supplementary checks measure numeric coordinates, whole-table agreement and routing tier. Any additional remedies require a fresh set of unseen data.
