from results import read,Path,mnames
out=Path('deliver4')
a=read(out/'measurements.json')
pb=a['parsebench'];refs=a['parsebench_reference'];dp=a['dpbench']['paddle']
t,fmt,txt=mnames
def v(p,k=txt,s='full'):return pb[p][k][s]['score']
def bounds(b):return f'{b[0]:+.5f} to {b[1]:+.5f}'
def pct(v):return f'{100*v:.1f}%'
def triple(p):return ', '.join(f'{v(p,k):.5f}' for k in mnames)
def timing(tag,d):
 return f"{tag} processed {d['docs']} PDFs in {d['elapsed_s']:.2f} seconds. That is {d['pages']/d['elapsed_s']:.2f} pages per second, {d['ocr']} pages sent to OCR and a sampled process-tree peak of {d['sampled_pss_peak_MiB']:.0f} MiB."
lines=[]
def add(s):lines.append(s.strip())
scorecount=sum(v('paddle',k)>refs[k]for k in mnames)+sum(x['delta']>0 for x in dp['all'].values())
add(f"""LIBRARIAN   /   CPU scan recovery
Nampara engineering report
December 26, 2026
Local commit {a['commit']}
Previous delivery {a['versions']['prior']}

The result

Librarian placed ahead of the Nutrient references on {scorecount} of 7 full-set measures selected for this project. This is an internal comparison. Each full set includes development pages. The comparison covers four OpenDataLoader and three ParseBench measures. Charts, visual grounding, extraction cost and a total ParseBench score are outside this claim. Nutrient software was never run here.

The seven results use four logical CPU threads, the local selective Paddle reader, standard plain output for OpenDataLoader, and visible link labels on ParseBench. This requires OCR model files. There was no GPU, cloud OCR, external table or layout model or generative vision model. Librarian still uses its embedded classifiers. The CPU comparisons used a Linux VM. An actual low-end laptop or Mac mini will have different throughput.

With OCR off the tally is five of seven. Conventional clickable Markdown with selective OCR reaches six of seven. The full comparison with visible labels reaches seven of seven. Section structure remains a weakness on reserved pages. Financial reviews need extra care because clean-looking hidden digits can be wrong.

What closed the text gap

Prior clickable Markdown scored {v('prior_rich'):.6f}. Rendering those same saved layouts with just visible link labels scored {v('prior_labels'):.6f}. That isolated change was worth {v('prior_labels')-v('prior_rich'):+.6f}, equivalent to {pct((v('prior_labels')-v('prior_rich'))/(refs[txt]-v('prior_rich')))} of the original gap. The new parser and selective reader added {v('paddle')-v('prior_labels'):+.6f} under that same projection. The final score was {v('paddle'):.6f}, a margin of {v('paddle')-refs[txt]:+.6f} over the published {refs[txt]:.5f}. On the reserved half, the same-projection parser change was {v('paddle',txt,'hold')-v('prior_labels',txt,'hold'):+.6f}.

Consider a PDF that prints “account history” over an invisible hyperlink. The spoken copy should contain those two words. The destination can be a hundred characters long. The --link-labels option keeps that destination in layout JSON and emits the words in Markdown. A printed address stays visible. The default clickable Markdown remains available. The developer check in verify_projection.py exercises the CLI on both forms of hyperlink.

Conventional clickable text scored {v('paddle_rich'):.6f} with selective Paddle and {v('multilingual_rich'):.6f} with multilingual OCR. This matters if Markdown must carry every link. The all-seven result is specific to the visible-label output. The benchmark improvement includes work on heading structure, fragment joins, transcript recovery and output rendering. It cannot be attributed to OCR alone.

ParseBench

Scores below are tables, semantic formatting and content faithfulness, in that order. There are 503 scored table cases, 456 formatting cases out of 476 inputs and 506 text cases. The evaluator assigns no primary formatting score to 20 inputs. Some group inputs overlap. Each complete score is weighted by eligible cases.

Nutrient DWS (Agentic) published results are 0.72130, 0.64660, 0.84450. The pinned leaderboard marks the entry unverified. Individual Nutrient results for paired testing are unavailable here.

Previous selective, clickable    {triple('prior_rich')}
Previous selective, labels       {triple('prior_labels')}
OCR disabled, labels             {triple('off')}
New selective, clickable         {triple('paddle_rich')}
New selective, labels            {triple('paddle')}
New multilingual, clickable      {triple('multilingual_rich')}
New multilingual, labels         {triple('multilingual')}

Reserved documents

ParseBench cases are partitioned by source. The reserved aggregates compare Librarian builds on exactly the same cases. The public vendor reference covers the full benchmark. Treat the reserved results as regression checks. We have consulted these aggregate scores in successive engineering cycles. A fresh external test carries extra weight.""")
for k,name in zip(mnames,['Tables','Formatting','Text']):
 x=a['reserved_pairs'][k];r=x['recover_minus_oldlabels']
 add(f"{name}, labels in both builds. {x['n']} scored cases across {x['clusters']} source groups. Previous {v('prior_labels',k,'hold'):.5f}, current {v('paddle',k,'hold'):.5f}. Change {r['mean']:+.5f}, paired 95% interval {bounds(r['cluster_bootstrap_95'])}. {r['improved']} improved, {r['equal']} tied, {r['worse']} declined.")
add("""The formatting regression is reproducible. With identical link handling, the previous build scored 0.68999 on the reserved cases. I replayed that build's stored word positions and style observations through the new layout code without rerunning OCR. The result was 0.68514. The full new parse scored exactly the same on this measure. Normalized title accuracy slipped from 0.61186 to 0.60813 and normalized text styling from 0.76341 to 0.75662. Layout reconstruction on the earlier input is sufficient to reproduce the loss. The replay also recreated all 254 final reserved text files byte for byte from their own final layout inputs. The next evaluation should check both missing real titles and excessive suppression of bold or italic body text on fresh documents.

Text with the same output policy rose on nine reserved cases, tied on 242 and declined on two. The combined lift from the parser and the visible-link setting was 0.00490 on the reserved text split. Of that, 0.00443 came from link handling alone. These are paired comparisons between local releases.""")
add("""OpenDataLoader, also called DP-Bench

The reference consists of the stored Nutrient output rescored with the same OpenDataLoader evaluator. Each interval uses 20,000 paired page resamples. The full set covers 200 pages and the reserved group is the 100 even-numbered pages. Each measure has its own eligible count.""")
for subset,name in [('all','Full run'),('holdout','Reserved run')]:
 add(name)
 for k,title in [('overall','Overall'),('nid','Reading order'),('teds','Tables'),('mhs','Headings')]:
  r=dp[subset][k]
  add(f"{title}, {r['n']} pages. Librarian {r['librarian']:.5f}, Nutrient {r['nutrient']:.5f}. Gap {r['delta']:+.5f}, paired 95% interval {bounds(r['page_bootstrap_95'])}. Page counts give {r['wins']} ahead, {r['ties']} tied and {r['losses']} behind.")
add("""The full-set mean measures the size of gains and losses. For example, Librarian led the overall score on 92 pages and trailed on 99. The reserved intervals include zero on all four measures. The aggregate results cannot establish a general lead on unfamiliar documents.

Why headings trail on the reserved pages

Both parsers predicted 71 headings for 71 references. The benchmark checks the section structure, the titles and the paragraphs attached to them. It treats all Markdown heading depths alike. A change to the number of hash marks alone earns nothing.

Librarian reproduced the exact structural shape on 31 of 44 pages. Nutrient did so on 34. Librarian undercounted titles on five pages and overcounted on four. These errors cancel in the total count. The structure penalty relative to Nutrient was 0.03851. The title text recovered 0.00507 and section content recovered 0.00340. The remaining deficit was 0.03004. The attribution in heading_losses.py recomputes every score with each text contribution enabled separately and averages both orders. A single boundary mistake can affect several terms.

The full-set heading score rose from 0.84296 to 0.87356. Development pages rose from 0.86024 to 0.91221. Reserved headings stayed at 0.81822. Aggregate-only diagnosis protects the reserved pages from case-by-case fixes.

On 79 native development pages, 51 with scorable headings, a separate diagnostic found that the existing blocks offered a fuzzy match for 90 of 96 reference titles. Joining adjacent blocks left the count at 90. Separating source lines reached 91. Splitting at wide gaps reached 93. Regrouping scattered words by their PDF line identity made all 96 available. Of 3,442 geometric alternatives including aligned two-line wraps, 95 references had an exact normalized candidate. The reference labels help choose these candidates in the diagnostic. The production parser must select them without access to labels. This is the strongest next lead for headings.

The code in this release checks candidate headings against sibling panels, numbering, list runs, rules and surrounding columns. It also gives eligible cased OCR headings a second check with the embedded heading classifier. Uncased writing systems keep their previous treatment. The independent page tests below measure the practical consequences.""")
hh=a['fresh_headings']
for k,s in [('native','Native arXiv pages from 27 papers, with outline cues stripped'),('searchable','Searchable English OmniDocBench scans with a generated hidden layer'),('bare','The same OmniDocBench images supplied as image-only scans')]:
 l,r=[hh[k][tag]['all']for tag in ('baseline','candidate')]
 c,d=l['counts'],r['counts']
 add(f"{s}. On {d['pages']} pages with {d['references']} reference titles, title F1 moved from {l['metrics']['f1']:.5f} to {r['metrics']['f1']:.5f}. Matches moved from {c['matches']} to {d['matches']}. Unmatched predictions moved from {c['predicted']-c['matches']} to {d['predicted']-d['matches']}. Recall moved from {l['metrics']['recall']:.3f} to {r['metrics']['recall']:.3f}.")
add("""On the image-only sample the new build produced 368 fewer unmatched title predictions, a reduction of 76.7%. The paired 95% interval on title F1 improvement was +0.1426 to +0.3031. Each release matched 88 of 177 references. Overall recall remains about half. These counts do not establish that every individual title was retained.

The two OmniDocBench versions share source pages. Title F1 uses matched title strings. It measures a different outcome from the OpenDataLoader section score. Incomplete bookmark or page labels can penalize genuine subheadings.

How the scan changes work

A searchable PDF often contains a page image and an invisible transcript. A page can have excellent word coverage and a terrible transcript. The new checks look for clues such as broken words, clusters of stray letters, mixed interior capitals and improbable punctuation. For qualifying image-backed pages the reader compares an independent reading against the geometry and reliability of the first. The fallback can consider per-word quality when long words depress the earlier confidence measure. The numeric guard keeps an original amount intact when OCR fragments inside its box reconstruct it exactly.

The optional multilingual route starts with local Paddle OCR. On doubtful pages it asks Tesseract for the likely writing system. Depending on the suggestion and installed packs, it can try up to two alternatives. It checks script, occupied area, confidence, fragmentation and support for confident digit sequences. The guard has limits. Examples include sparse text, unsupported scripts, script detection errors and digits split across words. The checks rely on existing OCR models. No new model was trained in this cycle.

Independent script challenge

We generated 36 pages from multilingual Unicode UDHR texts. Each language has four pages across font families and degradation conditions. Four English pages serve as controls. The eight other languages contribute 32 pages. Each comparison uses the same pages. Trigram F1 checks overlapping sequences of three normalized characters. Character error rate measures edits relative to the reference. These are synthetic print tests on familiar public translations. Font, content and degradation vary together. Real handwriting and real camera photos remain outside this test.""")
lang=a['languages']
for k,name in [('non_English','All non-English'),('clean','Clean non-English'),('faded','Degraded non-English'),('ben','Bengali'),('sin','Sinhala'),('kan','Kannada'),('tam','Tamil'),('tel','Telugu'),('hin','Hindi'),('arb','Arabic'),('tha','Thai'),('eng','English')]:
 b,c=[lang[z]['groups'][k]for z in ('baseline','candidate')]
 add(f"{name}, {b['n']} pages. Trigram F1 {b['means']['trigram_F1']:.4f} to {c['means']['trigram_F1']:.4f}. Character error {pct(b['means']['CER'])} to {pct(c['means']['CER'])}.")
add("""Sixteen non-English pages improved on trigram F1, fifteen tied and one Telugu page declined. The stratified paired 95% interval for the overall trigram change is +0.1609 to +0.3358. Bengali and Sinhala still have large residual errors. Character error can exceed 100% when extra symbols are inserted. The small sample and shared source limit the scope of these results.""")
add("""When the inbox language is known

A separate test supplied the language of each batch and used local Tesseract in a clean workspace. On the same 32 pages the resulting error rate was 6.35%. With a declared language the Bengali error was 8.48%, Sinhala 0.68% and Thai 36.89%. The automatic route preserved excellent Thai results. Language information can make a large difference when automatic routing lacks evidence. The best reader varies by script and document. This control also changes readers. Its scores have no role in the seven public comparisons.""")
b=a['language_inbox']
for key,title in [('all','All four languages'),('ben','Bengali'),('sin','Sinhala'),('tam','Tamil'),('tel','Telugu')]:
 x,y=[b[z]['groups'][key] for z in ('auto','declared')]
 if key=='all':add("""I repeated that comparison on 16 new synthetic pages using previously unused text from four Universal Dependencies test corpora. Both routes used the final code and the same image files. This test deliberately targets the scripts under discussion, with just four pages per language. The declared-language route knows the language in advance.""")
 add(f"{title}. Automatic character error {pct(x['means']['CER'])}. Declared-language error {pct(y['means']['CER'])}. Trigram F1 {x['means']['trigram_F1']:.4f} and {y['means']['trigram_F1']:.4f}, respectively.")
add("""The kit includes a known-language batch command for this use case. On these new inputs, the automatic and declared-language routes averaged 27.17% and 2.24% character error across four targeted languages. On Telugu, the automatic route had slightly lower character error and the declared route had higher trigram F1. The inbox helper takes a language chosen by the operator.

Real scans and damaged transcripts

The next tests use the independent XFUND and receipt samples. Macro character trigram F1 tolerates differences in reading order. It cannot establish that a value landed in the correct field. The XFUND sample covers German, Spanish, French, Italian, Portuguese, Japanese and Chinese. The 28 degraded images are transformed copies of pages in the 56 originals. Treat them as paired conditions.""")
for k,tit in [('form','Real XFUND forms'),('faded','Degraded XFUND copies'),('receipt','Real SROIE receipts')]:
 x,y,z=[a['fresh_scans'][i]['groups'][k]for i in ('baseline','candidate','multilingual')]
 add(f"{tit}, {x['n']} cases. Prior selective {x['means']['trigram_F1']:.5f}, new selective {y['means']['trigram_F1']:.5f}, optional multilingual {z['means']['trigram_F1']:.5f}. For multilingual relative to the previous release, the paired 95% interval is {bounds(z['vs_baseline']['trigram_F1']['interval95'])}.")
add("The eight blank or ruled controls produced nonempty results on "+', '.join(str(a['fresh_scans'][i]['groups']['blank']['totals']['nonempty'])for i in ('baseline','candidate','multilingual'))+" pages respectively.")
add("""I selected 20 additional XFUND forms from five languages, excluding the earlier source images. I preserved the original pixels and inserted a weak hidden reading generated by English Tesseract from a reduced-resolution copy. This simulates legacy searchable files. The final parser requested OCR on five pages, up from three. Trigram F1 rose from 0.6903 to 0.7301. Exact entity recall rose from 0.3528 to 0.4133. Digit-run F1 rose from 0.6182 to 0.6433. Two documents improved, eighteen tied. The paired interval on the trigram change runs from zero to +0.0930. The weak layer remains a substantial source of errors.

One synthetic development diagnostic involved nine forms with paired correct and noisy invisible layers. Correct amounts on damaged copies rose from 91 of 126 to 106 of 126. Word F1 increased from 0.8717 to 0.9726. On correct copies, a first implementation split two decimal values. The final guard restored 126 of 126 exact amounts. Word F1 on those clean copies slipped from 1.0000 to 0.9978. This diagnostic informed the repair.

A separate 72-page experiment explored a luminance adjustment. The existing reader already got every target digit sequence on 48 faded pages. Its character error was 0.160%. The experimental adjustment scored 0.107% and its interval includes zero change. Three of 12 no-text controls produced false text with both methods. Those three included abstract shapes. I left the adjustment out of the parser.

A material risk for legal work

The fresh number test used 16 synthetic forms, each in four versions. Within each set of four, every version printed the same values. The hidden layer was accurate, plausibly wrong, visibly garbled or absent. The old and final releases got the same field-level results in all 64 files. The correct and image-only versions each yielded 192 of 192 fields exactly. In the garbled version, the reader repaired 87 of 96 altered fields and retained 96 of 96 correct fields.

In the plausible-error version the parser accepted all 48 wrong digits. Each form carried a changed date, an identifier and an amount in the hidden transcript. All 16 transcripts looked reasonable, so the parser skipped the second read. An invoice can look perfect on screen and give a search tool a different value.

The separate number-review utility compares positions in the hidden transcript with a fresh reading of the printed page. It redacts values by default, reports discrepancies and leaves the original untouched. Reviewing a representative batch first is important. This adds another OCR pass. The seven benchmark scores and timed parser runs exclude it.

In a post hoc comparison with cached image-only readings, it flagged all 48 stale values and one additional low-confidence field. There was one alert among 192 clean fields. Heavily garbled labels caused a flood of additional alerts. Precision on that group was 96 out of 301, or 31.9%. The second check ran the complete utility on six new synthetic pairs in a shared layout family with changes to dates, money, signs and punctuation. It flagged all 18 deliberate changes with zero alerts on the 54 unchanged fields. The evidence is synthetic and narrow. Check important figures manually against the page. The utility can miss errors shared by both readers.

Performance and integrity

These isolated Linux timings used an AMD EPYC 9V74 virtual machine, a release build, four workers pinned to four logical CPUs on 200 single-page OpenDataLoader PDFs, or one worker on one logical CPU for 20 receipts. The memory sample sums proportional process memory, with approximately 100 milliseconds between polls. It can miss short spikes. Results are single runs with shared filesystem caches. The scan-only workload illustrates how document mix affects throughput.""")
for k,name in [('fast','OCR disabled'),('paddle','Selective Paddle'),('multilingual','Optional multilingual')]:add(timing(name,a['timing'][k]))
add(timing('Selective Paddle on receipts with one logical CPU',a['receipts_timing']['paddle']))
add("""The local Paddle engine directory was approximately 129 MiB. The tested Tesseract data directory added about 60 MiB. The distribution excludes the OCR engines, external model files and benchmark inputs.

The final source passed Rust formatting, strict workspace Clippy, 90 Rust tests across the core, native and persistence suites, and a separate CLI integration test compiled against the final binary. A first test build was killed during concurrent OCR. The serial retry passed. The release CLI also passed the four-way hyperlink projection check. A parser robustness run processed 1,424 of 1,470 files, covering 2,942 pages. It refused 25 locked and 21 broken or invalid files. Zero crashes and zero word-accounting failures were recorded. This sweep used the ordinary parser. Exact accounting cannot prove the transcription correct.

Build and evidence map

The local Git branch is codex/scan-recovery. The code is packaged for review with a Git bundle, two-commit incremental patch and tracked source snapshot. No push or pull request was made. The source is frozen at 10efe32. The earlier candidate was 33467a8. The earlier delivery was 903197c. The package starts with START-HERE.txt. There is no requirement to apply both the patch and bundle. They offer alternative installation paths.

Both final OCR profiles received a full ParseBench replay after the decimal guard. The OCR-off ParseBench figures came from 33467a8. That guard runs exclusively while reconciling an OCR reread. The OpenDataLoader results use the final executable for all three profiles. Conventional Markdown was reprojected from saved layouts with the same renderer and checked by reproducing the original output hashes. The scoring harness invoked the pinned official rules offline with language-model normalization disabled. Cached values were reused for unchanged development predictions and for complete byte-identical output groups. Changed reserved groups received full rescoring. Source and release details are in measurements.json and checks/.

The fresh heading checks, 112 external scan cases and 36 synthetic script cases use the first candidate. The independent 64-file field study, 20 additional XFUND forms, 16 second-source script cases, declared-language control, isolated timing and final robustness checks use the final binary. The exploratory contrast adjustment and numeric review utility are separate scripts.

OpenDataLoader and ParseBench are different experiments. The Nutrient configurations and validation status differ. The public data locators, pinned revisions, engine hashes, protocols and commands are included in the checks directory. The most defensible external claim identifies the seven measures, published sources, internal nature, OCR profile and visible-link projection. Run a new, independently selected mix of customer-like files with reviewed answers before making deployment commitments.""")
report='\n\n'.join(lines)+'\n'
assert '—' not in report
(out/'Librarian-Scan-Recovery.txt').write_text(report)
print(len(report),len(report.split()))
