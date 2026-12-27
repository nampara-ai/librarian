from pathlib import Path
import json
from results import read,out,refs,mnames
def narrate(a):
 pb=a['parsebench']
 qa=a['parsebench_paired']
 dp=a['dpbench']
 pp=dp['paddle']
 def x(k,h='full',m='content_faithfulness'):return pb[k][m][h]['score']
 def ci(t):return f'{t[0]:+.5f} to {t[1]:+.5f}'
 def pct(m):return f'{m*100:.1f}%'
 lines=[]
 pr=lambda s:lines.append(s.strip())
 old=x('old_tesseract')
 choice=x('old_paddle')
 now=x('paddle')
 won=sum(t['delta']>0 for t in pp['all'].values())+sum(x('paddle',m=m)>r for m,r in refs.items())
 pr(f'''LIBRARIAN   /   SCAN READING
Nampara    |    December 26, 2026    |    903197c

THE RESULT

Selective local Paddle OCR placed above the Nutrient reference on {won} of seven full-set scores. ParseBench text reached {now:.5f}. The reference is 0.84450. The remaining gap is {refs[mnames[2]]-now:.5f}, down from {refs[mnames[2]]-old:.5f}. The measured reduction is {pct((now-old)/(refs[mnames[2]]-old))}. The reserved OpenDataLoader pages also expose a heading deficit. A clean sweep remains open.

The comparisons use the same Librarian configuration for all seven rows. The CPU ran local PP-OCRv6 on selected material. OCR uses learned weights. No separately installed table model, layout model, generative vision model, remote inference service or GPU participated. The bundled engines directory measured approximately 129 MiB on this Linux host, including PDFium and ONNX Runtime. The OCR-off path retains the program's compiled decision trees.

Use the results as engineering evidence. Nutrient DWS (Agentic) has a published, unverified ParseBench entry. There is no paired ParseBench comparison against its predictions. On OpenDataLoader, we rescored available Nutrient predictions. No Nutrient software was executed. Public benchmark data may overlap training corpora. The full sets include development cases. Repeated aggregate checks make the reserved splits useful regression tests with limited independence.

WHAT CLOSED THE TEXT GAP

On the previous d77d3cc code, English Tesseract scored {old:.5f}. Switching to the existing local Paddle reader on that same code scored {choice:.5f}, a change of {choice-old:+.5f}. Moving from that control to the final code with Paddle added {now-choice:+.5f}. The reader choice accounts for roughly {pct((choice-old)/(now-old))} of the measured improvement in that sequence. The final Tesseract run scored {x('tesseract'):.5f}. The OCR-off run scored {x('off'):.5f}.

A PDF can display a sharp photograph of a page and contain a poor, invisible transcript. The new selective path checks the transcript for signs of damage, including fragments and punctuation inside letter sequences. On qualifying single-image pages it asks the local reader to inspect the pixels. It checks character volume, recognition confidence and overlap between the old and new word boxes. The reader starts each image with a fresh script choice so that the previous document cannot set the language preference.

Matches reuse source slots. Displaced words retain links in the word map. Unmatched source words stay. Ambiguous numerical merges and low-confidence numerical changes keep the source reading. A wrong source value can survive, and a confident OCR reading can still be wrong. Weak pages and conflicts require image review. A failed confidence check keeps the previous transcript. A reader execution error may still fail the file. This code does not independently authenticate text.

The development diagnostic exposed script gaps on Sinhala and Bengali material. The bundled reader can emit a different writing system when the required recognizer is absent. This remains a risk on multilingual files. Development experiments with additional Tesseract languages and a larger universal render did not displace the local Paddle configuration. No new models were trained in this work.''')
 pr('PARSEBENCH   /   HIGHER SCORES ARE BETTER')
 for k,label in zip(mnames,['Table composite','Semantic formatting','Content faithfulness']):
  r=pb['paddle'][k]; t=r['full']
  pr(f'''{label}. Scored {t['n']} of {t['inputs']} inputs. Full scores with OCR off {x('off',m=k):.5f}, Tesseract {x('tesseract',m=k):.5f}, Paddle {t['score']:.5f}, Nutrient {refs[k]:.5f}. The Paddle difference from the published reference is {t['score']-refs[k]:+.5f}.

Paddle development {r['dev']['score']:.5f} on {r['dev']['n']} scored cases. Reserved {r['hold']['score']:.5f} on {r['hold']['n']}.''')
  q=qa[k]
  for field,description in [('gold_minus_assisted','prior Tesseract'),('gold_minus_paddle','prior Paddle')]:
   p=q[field]
   pr(f'''Reserved change against {description} {p['mean']:+.5f}. Source-cluster bootstrap 95% interval {ci(p['cluster_bootstrap_95'])}. {p['improved']} improved, {p['equal']} tied and {p['worse']} declined across {q['clusters']} source groups.''')
 pr(f'''Full scores weight each half by eligible cases. The formatting evaluator returns no primary score for 20 inputs. Table and text-format tasks share some underlying documents. Do not add the counts as distinct files. Compare the published Nutrient values to full-set scores only.

OCR-off formatting moved from {x('old_off',m=mnames[1]):.5f} to {x('off',m=mnames[1]):.5f}. The table change removes inferred emphasis from cell strings, which can affect a formatting score. The engine keeps the font evidence on the words.''')
 pr(f'With Tesseract held fixed, formatting moved from {x("old_tesseract",m=mnames[1]):.5f} to {x("tesseract",m=mnames[1]):.5f}. With Paddle held fixed it moved from {x("old_paddle",m=mnames[1]):.5f} to {x("paddle",m=mnames[1]):.5f}. The Tesseract run scored slightly higher on tables. The seven comparisons in the scorecard all use the Paddle profile.')
 pr('OPENDATALOADER BENCHMARK   /   DP-BENCH')
 for scope,name in [('all','All pages'),('holdout','Reserved even-numbered pages')]:
  pr(name.upper())
  for k,label in zip(['overall','nid','teds','mhs'],['Overall','Reading order','Tables','Headings']):
   d=pp[scope][k]
   pr(f"""{label}, {d['n']} cases. OCR off {dp['librarian'][scope][k]['librarian']:.5f}, Tesseract {dp['tesseract'][scope][k]['librarian']:.5f}, Paddle {d['librarian']:.5f}, Nutrient {d['nutrient']:.5f}. Paddle gap {d['delta']:+.5f}, paired 95% interval {ci(d['page_bootstrap_95'])}.""")
 pr('The layout engine was developed on odd-numbered pages. The even-numbered results above use aggregate comparisons only. A 20,000-replicate bootstrap resamples paired pages for OpenDataLoader and source groups on reserved ParseBench. Each interval measures sample uncertainty and omits additional selection and training uncertainty. Every OpenDataLoader interval on the reserved half spans zero.')
 pr('WHY THE ORIGINAL SCANS SLIPPED')
 pr('''The original OmniDocBench diagnostic had 48 English page images with searchable copies. Twenty-four pages contained scored tables. Predicted table count stayed at 41. All 2,357 cell records agreed after excluding style spans. The rendered table strings changed on 16 pages because Librarian inserted inferred emphasis inside cells. This moved the measured score from 0.30842 to 0.29543.

Keeping inferred weight and slant out of cell strings restored 0.30842. Reusing horizontal strokes raised the score to 0.37563. Eight pages improved, thirteen tied and three declined. The lift was positive after removing any one page. This sample informed the repair. The title F1 on the 48 pages reached 0.62295. On 60 generated controls the two versions matched all 2,110 expected cells, with no false tables on 18 negative cases. The generated cases were too easy to measure additional improvement.

The engine needs a header, repeated column gaps in numeric rows and a group of aligned horizontal lines. It preserves existing vector rules. A follow-up applied the same checks to pages read entirely by OCR. In the first diagnostic on 64 separate crops, 39 image-only misses all lacked saved rules. On 32 discordant pairs the bare version had at least as many digit-bearing tokens as its searchable copy. Token counts alone provide no guarantee of accurate values.''')
 pr('FRESH TABLE CHECKS')
 d=a['outside_table']; q=a['outside_table_paired']
 pr('The initial 64 PubTabNet image crops span 64 separate scientific articles, half simple and half with merged cells. Each crop has a bare and a searchable copy made with English Tesseract. These are different representations of the same material. This set became diagnostic when the raw OCR branch was investigated.')
 for k,label in [('searchable-fast','Searchable, OCR off'),('searchable-selective','Searchable, selective Paddle'),('bare-selective','Image only, selective Paddle')]:
  l=d['old_paddle'][k];r=d['paddle'][k];u=q[k]
  pr(f"""{label}. Found tables in {l['with_table']} then {r['with_table']} of 64 crops. TEDS moved from {l['teds']:.5f} to {r['teds']:.5f}. Paired change interval {ci(u['teds']['interval95'])}. Exact numeric assignment F1 moved from {l['number_at_label_pair']['f1']:.5f} to {r['number_at_label_pair']['f1']:.5f}. Its paired change interval is {ci(u['number_at_label_pair']['interval95'])}.""")
 pr('A change within the series merits attention. On the searchable copies, the first selective reader revision reached 0.51226 TEDS and 0.10989 numeric assignment F1. The numeric protection and agreement checks that followed scored 0.50654 and 0.09620. Retaining an ambiguous source value can preserve an earlier OCR error. I kept the protection because a confident page average gives limited evidence about a disputed digit.')
 b=a['blind']
 r=b['candidate']['all'];l=b['baseline']['all'];u=b['candidate']['paired']
 pr(f"""A separate 48-article check tested the final raw OCR change in isolation. It used image-only tables with 24 simple tables and 24 spanning cases. The original 64 articles were excluded. The generator and selection were locked before the candidate run. Both builds used the same Paddle files.

On 46e70f4, Librarian found tables in {l['with_table']} of 48 crops. On 903197c it found them in {r['with_table']}. TEDS moved from {l['teds']:.5f} to {r['teds']:.5f}. Paired change {u['teds']['change']:+.5f}, 95% interval {ci(u['teds']['interval95'])}. {u['teds']['up']} improved, {u['teds']['ties']} tied and {u['teds']['down']} declined. Structure score moved from {l['shape']:.5f} to {r['shape']:.5f}. Exact numeric assignment F1 moved from {l['number_at_label_pair']['f1']:.5f} to {r['number_at_label_pair']['f1']:.5f}. Paired change interval {ci(u['number_at_label_pair']['interval95'])}.

The exact numeric test requires the right value with the right row label and column label. Misspelling either label costs credit. The table scorer measures the whole reconstructed table. These measures are separate from ParseBench and its published references. A correct-looking table can have the wrong amounts in the wrong places. Keep human review for tables used in contracts, accounting or filings.

The external table sets are scientific crops. Both use a common source distribution. They do not test locating a table inside a whole legal file, copier artifacts or the original training overlap of third-party OCR weights.""")
 pr(f"""On simple tables, detection rose from {b['baseline']['simple']['with_table']} to {b['candidate']['simple']['with_table']} of 24. On spanning tables it rose from {b['baseline']['span']['with_table']} to {b['candidate']['span']['with_table']} of 24. The 95% interval for the overall change in structure score is {ci(u['shape']['interval95'])}.""")
 pr('On ParseBench, 46e70f4 and 903197c produced identical Paddle output on every reserved table and every text and formatting input. One development table changed. The new table signal is most useful on image-only tables. Its independent test and the public table comparison measure different workloads.')
 pr('FRESH TEXT CHECKS')
 t=a['outside_text']
 for k,label in [('old_tesseract','Previous Tesseract'),('tesseract','Final Tesseract'),('old_paddle','Previous Paddle'),('paddle','Final Paddle')]:
  g=t[k]
  form=g['forms']['metrics']; hist=g['old_scans']['counts']; mult=g['multi_column']['counts']
  pr(f"""{label}. Word F1 on 50 FUNSD forms {form['word_f1']:.5f}, within-entity pair recall {form['entity_bigram_recall']:.5f}. The 36 historical scans recovered {hist['exact_present_hit']} of {hist['present']} exact phrases and passed {hist['exact_ordered']} of {hist['order']} ordered pairs. The 36 multi-column pages passed {mult['exact_ordered']} of {mult['order']} exact ordered pairs. Both phrases were present in {mult['exact_both']} pairs.""")
 pr('Forms use per-page token counts with multiplicity. The historical and multi-column tasks use selected positive text and order checks from olmOCR-bench. They measure exact phrase presence and order, with no credit for missing anchors. The historical scans remain difficult. These are custom diagnostics. No official FUNSD or olmOCR-bench rank is claimed.')
 pr('FOUR LOGICAL CPUS')
 tim=a['timing']['data']
 pr('Linux x86-64 on an AMD EPYC host, affinity 0 through 3. These measurements use the release build with four parser jobs. The processor and storage differ from the Mac mini. All 200 OpenDataLoader cases were parsed for each timed pass, with JSON, words, Markdown and furniture. One warm-up and three rotating measured runs per mode used separate output folders. Times include process startup and output writes. Benchmark scoring and engine installation are excluded.')
 for k,z in [('fast','OCR off'),('ocr','Tesseract'),('paddle','Paddle')]:
  r=tim[k]
  pr(f"""{z}. Median {r['median_s']:.2f} seconds or {r['pages_per_s']:.1f} pages per second. The OCR route ran on {r['ocr_pages'][0]} pages.""")
 mem=read('memory.json')
 for k,z in [('forms','50 forms'),('mixed','the mixed OpenDataLoader set')]:
  v=mem[k]
  pr(f"""An additional instrumented Paddle run on {z} took {v['elapsed_s']:.2f} seconds for {v['pages']} pages. OCR ran on {v['ocr']} pages. Sampled proportional memory across the process tree peaked at {v['sampled_pss_peak_MiB']:.0f} MiB. Sampling with a 100 millisecond wait between process surveys can miss brief peaks.""")
 pr('CHECKS AND RECOMMENDATION')
 assert all(t in Path('chain.done').read_text().splitlines() for t in ['rawsweep','rawsuite','timed','memory','provenance'])
 v=read('provenance-check.json')
 assert all(not x.get('out_of_range')and not x.get('self')and not x.get('cycle') for x in v.values())
 pr(f'On the final build, Rust formatting, strict workspace Clippy and 78 focused tests passed. The default parser robustness sweep covered 1,470 files. It parsed 1,424 files spanning 2,942 pages. It refused 25 password-protected files and 21 damaged or invalid PDFs. The sweep reported no crashes, timeouts or word-accounting failures. This sweep exercises OCR off. The OCR-enabled batches are recorded separately. Parallel experiments exhausted available memory during compilation. I split work into smaller batches and repeated the interrupted checks.')
 pr(f'The output check across all three final modes on both public benchmarks examined {sum(t["conflict_edges"] for t in v.values() if "conflict_edges" in t):,} recorded conflict edges. The scan found no out-of-range target, self-reference or cycle. Some files repeat across profiles. A valid reference identifies the competing token. An image check is still necessary to establish which token is correct.')
 pr('The branch is local. Review and import instructions are in START-HERE.txt. The source bundle includes the five earlier local revisions after 240a0e8 plus the raw OCR change. The incremental patch starts at d77d3cc. The separate source archive contains the full tree at the candidate commit.')
 pr('For general document intake, try selective Paddle on a representative folder. Work with copies and review flagged pages against their images. Use the OCR-off profile for material known to have reliable embedded text. Retain the JSON word map and source links. High-value fields should stay behind a separate verification step.')
 pr('The strongest next test for text is a fresh set of older scans with independent transcriptions and known scripts. Measure missing lines, unsupported-script substitutions and numeric changes. Keep the current public scores as regression checks. Reserve new customers and publishers for an untouched acceptance sample.')
 return '\n\n'.join(lines)+'\n'
if __name__=='__main__':
 (out/'Librarian-Scan-Reading.txt').write_text(narrate(read(out/'measurements.json')))
