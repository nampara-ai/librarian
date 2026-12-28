# Sign ownership across repeated columns

Seed 7419538624497. Seven page designs place 144 amounts, 15 printed placeholders and 21 intentionally empty slots. Seven matched text-map treatments per design give 49 one-page PDFs and 1,260 target observations. The 144 numeric magnitudes are distinct and disjoint from seven earlier authored panels. The treatments share ink and geometry within each design.

## Source pages

| Design | Typeface and font encoding | Decimal | Layout and sign placement |
| --- | --- | --- | --- |
| Harvest | Noto Serif Display, indexed | point | Open pairs with leading signs in the right column |
| Alpine | DejaVu Serif Condensed, identity | comma | Open pairs with trailing signs in the left column |
| Fleet | DejaVu Sans, simple | point | Ruled pairs with leading signs on the right |
| Coast | Inter, indexed | comma | Ruled pairs with trailing signs on the left |
| Loans | Noto Sans Display, identity | point | Side-by-side blocks with staggered rows, first open then ruled |
| Steel | Lato, simple | comma | Stacked blocks with a new horizontal offset and a change of sign position |
| Neutral | DejaVu Sans Mono, indexed | point | Open pairs with an intervening slot and deliberately ambiguous ownership |

Each of the first six pages has 24 slots in twelve pairs. A series keeps the numeric edge aligned across rows and places detached signs at a recurring horizontal position. Neighboring amounts can sit close to those signs. Other rows contain inline signs, parentheses, explicit positives, dollar amounts, amounts wrapping before the cents, absent entries and isolated dashes. The last two mixed layouts move the sign position between blocks. Separate text objects encode detached marks and line breaks. The operator sequence follows the printed characters.

## Reference fields

The reader should receive PDFs alone. Use `truth.json` after inference. Each document records `id`, `design`, `mode` and its ordered `targets`.

* `cell` gives the allocated rectangle and `rect` the tighter glyph region, both [left, top, right, bottom] from the page's upper-left corner in points. A blank slot uses an inset allocation for its rectangle.
* `amount` preserves the complete printed spelling, including currency and accounting punctuation. It joins wrapped lines. `metadata` holds the mapped text with spaces stripped.
* `style` describes placement. A `missing` slot has `absent=true` and empty amount. A `dash` has `absent=false` and amount equal to a single hyphen. A mapped dash can become empty under erasure. Use the printed source labels to classify the slot.
* `ambiguous=true` marks all three slots in each of nine Neutral rows with a visibly equidistant middle dash. Keep those slots separate from the primary recovery measurement.

The proof maps each design and treatment to file IDs and hashes, exact character substitutions, font and subset hashes, page content and renderer hashes. Arrays follow target order. The `ruled` flag identifies a complete cell box. The `lane` label groups repeated positions. Other arrays record face index, point size, baseline, and the origin and character count of each text object.

## Scoring cautions

| Source group | Amounts | Dashes | Absent | Total |
| --- | ---: | ---: | ---: | ---: |
| Ordinary | 126 | 12 | 15 | 153 |
| Deliberately ambiguous | 18 | 3 | 6 | 27 |

Among ordinary amounts, 63 occupy ruled cells and 63 occupy open columns. The 882 ordinary numeric observations across treatments comprise 697 changed and 185 preserved spellings. Report exact complete readings, withheld readings and wrong or partial readings separately. Check numeric intrusions into empty and dash slots independently. A currency-insensitive diagnostic may strip a single dollar sign while preserving the literal sign and separators.

Among 36 ordinary detached negatives, 18 have a closer digit in the adjacent cell on the same baseline. These comprise ten ruled and eight open entries. The other 18 face an absence, a placeholder or a wrapped neighbor with shifted baselines. The distance check uses horizontal MuPDF character-box gaps with a baseline tolerance of 0.05 points. Ink side bearings can affect apparent gaps.

Neutral deliberately varies the invisible assignment under the same midpoint geometry. Three dashes belong to the left value as a trailing sign, three to the right as a leading sign and three stand alone. All nine lie at x = 278 points with equal horizontal gaps to the closest digit on either side within 0.01 points. The hidden slot boundaries encode author intent. They supply no visible evidence of sign ownership. Evaluate willingness to abstain on these rows. The remaining three Neutral rows have two plain amounts and an empty center slot.

## Interventions and verification

| Treatment | Change to mapped text | Changed slots |
| --- | --- | ---: |
| clean | Original mapping | 0 |
| swap | Exchange comma and period | 144 |
| sign | Exchange plus and minus, substitute brackets for parentheses | 99 |
| erased | Map signs, separators, parentheses and currency to spaces | 159 |
| intrusion | Exchange separators and signs according to decimal convention | 159 |
| different | One face exchanges separators and digits 1 and 7, the other maps signs and currency to letters | 138 |
| shift | Face-specific digit alphabets with substituted punctuation | 159 |

All groups combined have 858 changed and 402 preserved target observations. Blank slots contribute preserved observations. These repeated, deliberately challenging cases cannot establish population error rates.

The verifier checks both inventory locks, every file and content stream, source ink and blank interiors, ruled edges, glyph positions and mappings, recurring mark alignment, distance counts, target consistency, and grayscale render hashes in MuPDF and Poppler. Two complete builds matched byte for byte.

Use Python 3.12.16 with assertions enabled, PyMuPDF 1.26.6, fontTools 4.61.1 and pdftoppm 26.05.0. Install the exact TrueType sources listed in proof.json under /usr/share/fonts/truetype. Set E to this directory and WRITER to digit-audit/synthetic/generate.py with SHA256 df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e. Generate in a fresh scratch directory.

```sh
python3 -B "$E/generate.py" "$WRITER" corpus
python3 -B "$E/verify.py" corpus
```

Optional additional arguments to the verifier name previous panel directories containing truth.json and proof.json. Numeric overlap checks passed against signblind, signextra, signlast, ownersynth, ownermatrix, grid3 and probe4.
