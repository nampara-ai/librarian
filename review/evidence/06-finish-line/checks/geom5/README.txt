Exploratory geometry tests

The early geometry candidate changed two ledger controls. The final source narrowed its word-gap rule after a separate text regression. See panels.json and final-controls.json in the parent directory for the release comparison. The final release returned all 36 control files to the earlier 10efe32 output and retained all wide-panel repairs. The historical results in this subfolder describe the exploration. All native code changes to install are in the main source and incremental patch.

Development evaluation
odd.json uses the OpenDataLoader evaluator on 100 odd pages with cached layout
input unchanged. guard2.json is the separate native title-diagnostic replay
and includes aggregate input digests. The chart spread guard produced identical
odd Markdown as the earlier ungated candidate. The candidate changed 2 pages
relative to 10efe32. The exported HTML/Markdown tables on the ParseBench
development table split were unchanged across all 211 examples. The title
repair changed one Markdown document around two unaltered HTML tables. All 253
development text outputs remained byte-identical.

Local generated cases
Run these scripts from the directory containing a writable geom5/ folder with
reportlab installed. The generators emit PDFs under geom5/. They require
Python 3. Use charttest.py, controls.py, and order.py with no arguments.
Feed the source PDFs via the baseline CLI with --plain --json --words
--furniture, holding the PDFium build constant. Use output names initial
(forms), ctrlbase (ctrls), and orderbase (ordered). For each baseline folder
use the candidate librarian-core relayout example with PLAIN=1 FURNITURE=1
to rerun the exported *.layout.json, passing destination folder first and
all the layout files next. Destinations are newforms, ctrlnew, and ordernew.
Then use assess.py newforms, controls.py compare, order.py compare, and
verify-ctrl.py. Scripts expect all folders under geom5/. See the result files
for the expected totals and examples.

16 generated heading pages. Exact title string matches increased from
16 to 24 of 48. Both builds yielded one unmatched predicted heading.
Cards contributed the 8 added matches. Numerical grids held steady.
Neither version recovered every reference title of any generated page.

24 drawing order pages. Two typefaces, three drawing orders, four gutters.
All 12 wide panels read in the intended order after repair, up from zero.
All 12 narrow layouts retained their earlier row-major reading sequence.
All cases retain all expected words. The 5 and 20 point gaps remain ambiguous.

36 generated stress controls. Thirty-four unchanged. Two ledgers reassemble
a split caption. Correct full ledger titles improved from 2/6 to 4/6.
An earlier pre-guard build added headings to ledger columns. This motivated
the added horizontal plot-spread check. Replaying these same development
controls confirms zero new ledger-column headings. This statement concerns
changes from baseline. Existing errors remain and these cases provide
no external validation. No numerical threshold was fitted on these cases.
