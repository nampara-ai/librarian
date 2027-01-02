# Meridian contextual selector

This is a CPU experiment for the [Meridian 122](../README.md) TextOCR scene-word task.
It runs alongside the existing notebook. The notebook, its policy lock, Studio and the shipping reader stay unchanged.

## What changed

The prior policy promotes a strong first beam reading when the original six views disagree.
The new rules preserve those promotions. For each remaining word the rules compare up to five existing readings with the source photo's other original readings, character agreement across views, word frequency, spelling and semantic similarity. Near-duplicate boxes cannot vote as peers. Separated fragments can support each other when a single lexical bridge fits. A bridge contributes evidence only. Output stays within the existing candidates. Competing qualified alternatives leave the previous reading in place. Decisions never feed other decisions.

The selector uses English WordNet and GloVe. It favors ASCII letter shapes and can be wrong about rare names, codes and other languages. A small margin between two embeddings or an isolated dictionary entry gives limited evidence. Run per-word checks before promoting any policy.

## Exploratory results

The CPU pilot used a one-epoch adapter trained on 680 words. We inspected mistakes and tuned the rules on the remaining 220 words from 55 photos. These are development results. All six original views missed 34 words. The trained five candidates contained a match for 16 after case and whitespace folding.

| Policy | Folded / 220 | Literal / 220 | Folded edits | Literal edits | Available hits / 16 |
|---|---:|---:|---:|---:|---:|
| Six views | 184 | 182 | 61 | 68 | 0 |
| Prior disagreement | 185 | 183 | 59 | 66 | 1 |
| Context | 197 | 194 | 44 | 53 | 13 |
| Context with extra views | 198 | 195 | 43 | 51 | 14 |

Fourteen hits came from trained ranks 1 through 5 in counts of 1, 7, 4, 1 and 1. Thirteen matched literally. The additional views promoted a two-letter code from fifth place when two expanded reads agreed. The extra views came from rereading the source photographs with the frozen reader. Without those photos use the context-only result. None of the 220 words gained a character error under either score relative to either baseline. One reference appears transposed on the aircraft. A second mark occupies 9 by 7 pixels. Both are counted as misses. Eighteen hard references were absent from the trained five choices.

The other 680 development words used the original frozen reader because they trained the adapter. The selector changed zero of those decisions (558 folded, 548 literal), including 44 hard words with an existing match. After freezing the rule file, a separate check used the pilot adapter on 300 historical validation words from 76 photos. The selector again changed zero prior decisions (257 folded, 256 literal). Reversing input order reproduced every decision. These checks show no additional gains. The 200 fresh words are reserved for the notebook. See [the measurements](measurements.json) for counts and fingerprints.

## Replay

Use Python 3.11 or newer. The standard library handles the replay. Download [Princeton WordNet via NLTK](https://raw.githubusercontent.com/nltk/nltk_data/gh-pages/packages/corpora/wordnet.zip) and [Stanford GloVe 50d via Gensim](https://github.com/piskvorky/gensim-data/releases/download/glove-wiki-gigaword-50/glove-wiki-gigaword-50.gz) in their original compressed formats. Preserve their terms and credits (Princeton WordNet and Pennington, Socher and Manning, 2014). The loader verifies both SHA-256 digests against ranker.py. No model or photo files are committed here.

From a working directory containing the original input archive, the two resources and the extracted private pilot evidence, set CTX to this directory and run the following commands. Choose a new output directory each time.

```sh
python "$CTX/run.py" Meridian-122-Inputs.zip wordnet.zip glove-wiki-gigaword-50.gz pilot-replay --pilot pilot-evidence.json --recrops photo-evidence.json
python "$CTX/pilot_audit.py" pilot-replay/selected.json --root . --out pilot-replay/audit.json
```

The pilot scorer checks the hashes of the input bundle, beam.json and frozenbeam.json. Omit the recrops option to reproduce the ablation.

For the notebook's FULL or DEVELOP export use its existing ZIP. The fold reader checks the experiment signature, hashes of consumed files and membership of each fold. It takes the notebook's chosen epoch by default. The optional --epoch argument permits a separate development comparison. The optional --recrops input maps crop IDs to additional pairs of text and optical score. Document any partial coverage. The standard Colab path below uses the original view evidence alone.

```sh
python "$CTX/run.py" Meridian-122-Inputs.zip wordnet.zip glove-wiki-gigaword-50.gz colab-replay --colab Meridian-122-Results.zip
python "$CTX/colab_audit.py" Meridian-122-Inputs.zip Meridian-122-Results.zip colab-replay
```

The first command writes decisions.json with previous readings, selected text, original rank and reasons, plus selected.json and run.json. The second opens development labels independently and saves development-audit.json for all 900 development words. It compares with six views, beam disagreement and the actual notebook selection. Any new blank or increased per-word edit distance under folded or literal scoring against any of these comparisons returns a failure status. Report any losses. Neither command opens validation or fresh labels. An archive round trip using a local mixed-reader fixture reproduced all 900 decisions. The actual GPU run requires its own audit.

Run the unit checks from the repository root.

```sh
python -m unittest discover -s tools/meridian/gpu122/contextual
```
