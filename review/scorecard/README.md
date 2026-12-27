# Librarian document parsing scorecard

![Librarian scored above the Nutrient reference on seven selected full-set measures. On 42 eligible DP-Bench table pages the score was 84.12 against 70.81.](Librarian-Scorecard.png)

[Engineering report](../reports/Librarian-Finish-Line.txt) · [Unrounded scores](scores.csv) · [Suggested post](post.txt) · [Alt text](alt.txt) · [Review index](../../ROOT-REVIEW.md)

## Reading the comparison

Nampara measured its own CPU parser with selective local OCR. The seven means include development cases. DP-Bench overall overlaps its component scores. The references come from two different Nutrient configurations. The study used archived outputs and published scores. There was no direct run of Nutrient software. Differences use unrounded means on a 100-point scale. They measure score points. They do not estimate percentages of files read correctly.

| Suite | Measure | Scored | Librarian | Nutrient reference | Gap |
| --- | --- | ---: | ---: | ---: | ---: |
| DP-Bench | Overall | 200 | 92.27 | 88.51 | +3.76 |
| DP-Bench | Reading order, NID | 200 | 94.73 | 92.50 | +2.23 |
| DP-Bench | Tables, TEDS | 42 | 84.12 | 70.81 | +13.31 |
| DP-Bench | Headings, MHS | 107 | 88.07 | 81.90 | +6.17 |
| ParseBench v1 | Table composite | 503 | 74.19 | 72.13 | +2.06 |
| ParseBench v1 | Semantic formatting | 456 | 71.50 | 64.66 | +6.84 |
| ParseBench v1 | Content faithfulness | 506 | 84.70 | 84.45 | +0.25 |

### OpenDataLoader

The [archived Nutrient 1.0.1 evaluation](https://github.com/opendataloader-project/opendataloader-bench/blob/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109/prediction/nutrient/evaluation.json) agrees with the locally rescored reference. Librarian used plain output with page furniture retained. See the paddle profile in [paired results](../evidence/06-finish-line/checks/race-nutrient.json). The 42-page table comparison had 22 wins, 13 ties and 7 losses. The paired page bootstrap interval for the mean table difference is +5.31 to +22.36 points. It describes the evaluated pages. Development exposure limits generalization.

Across 200 pages, the overall score was higher on 92, equal on 9 and lower on 99. On the reserved half, headings scored 81.82 against 84.83. All four reserved comparison intervals include zero. An independently selected corpus is needed for a broader claim.

### ParseBench v1

The [leaderboard entry](https://github.com/run-llama/ParseBench/blob/565cf06b5c89250e128308a3c10a682da076f2ae/leaderboard.csv#L97) is Nutrient DWS (Agentic). The [benchmark record](https://github.com/run-llama/ParseBench/blob/565cf06b5c89250e128308a3c10a682da076f2ae/leaderboard/results.yaml#L401-L405) marks it unverified and reports missing published content, formatting and chart outputs. The comparison uses three of five dimensions. Charts and visual grounding are outside scope. The published numbers provide no paired vendor results here. The +0.25 content gap should be treated as a near tie.

Librarian used visible link labels with local scoring and LLM normalization disabled. See the recover profile in [ParseBench results](../evidence/06-finish-line/checks/race-pb.json). With clickable Markdown, content scored 84.26. Formatting yielded 456 scores on 476 inputs. The remaining 20 supplied no score. The text and table groups can share documents. The [scorer](../evidence/06-finish-line/checks/pbeval/scoretext.py) and [paired formatting check](../evidence/06-finish-line/checks/formatting-pairs.json) record the method.

### Reproduction

Run `node review/scorecard/render.cjs` from the repository root with Node.js, Inkscape and the Inter, Barlow Condensed and DM Mono fonts available. The renderer uses the two measurement JSON files and the [pinned vendor row](../evidence/06-finish-line/checks/nutrient-reference.csv). The PNG is the publication copy. The editable SVG uses locally installed fonts. The graphic identifies GitHub source a697872. The corresponding original build is baf1bad.
