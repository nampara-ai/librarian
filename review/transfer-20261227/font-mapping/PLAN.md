# Kepler font mapping trial, 27 December 2026

Base 546ad4e, identical CLI flags and cached dependencies for both builds.
Galileo's report at 50445e7 names two mechanisms in the development financial
pages. Explicit Type 1 digit names can provide independent evidence. A stale
Type 0 map paired with an anonymous subset lacking a Unicode cmap requires
another source of evidence. Keep the two counts separate.

## Decision fixed before opening blind scores

Use the unmodified native parser as baseline. Use the same parser with the
named digit probe as candidate. No OCR in the primary experiment. No corpus
identifiers, phrases, frequencies or learned mappings in the reader. No
additional suffix, font or issuer exceptions after opening the holdouts.
Count a changed monetary value as a win only when its printed position,
digits, sign and punctuation agree with independently established truth.
Count wrong, absent and ambiguous outputs. An exact baseline becoming wrong
fails the preservation check. Retain opaque names and unrelated controls
in the denominator. Keep coordinate recovery and Markdown structure separate.

* Development check. Run all 165 ParseBench 2 development financial pages
  in the Galileo split. Check 64 hand-labelled positions on the four pages
  with tabular digit names. Compare the remaining Markdown and page evidence
  with baseline. The independently screened 32 pages may differ from
  Galileo's private list. Leave his benchmark holdout untouched.
* Fresh originals. Independently source and visually annotate public
  documents outside these benchmarks. Document the search and any targeted
  selection. Count actual gains and losses separately from preservation.
  A clean page with no gains establishes no recovery rate.
* Paired stress test. Blind variants using a separate generator, alternate
  glyph styles, mapping errors, correct maps and unrelated fonts. Require
  unchanged rendering against the reference in both independent engines.
  Initial synthetic manifest SHA-256
  062bc2fb90ec3d20f5f22904207bdeda595d8ecf51a7f7df99f49f0c2b4c2be1.
  Treat variants sharing a face or a source page as related. If controlled
  variants of fresh real PDFs are available, keep those in a separate group.
* Secondary diagnostic. Test existing offline OCR separately on a small
  subset of the anonymous Type 0 failures. Attribute any gains to that
  profile. Report reading and row reconstruction separately.

No remote inference, benchmark annotations or paid services. No tuning on
the held-out outputs. The first completed blind run stays in the record.
