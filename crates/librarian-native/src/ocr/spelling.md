# spelling.bin

The letter model that `spelling.rs` reads. It holds the cost in bits of a letter after up to five others, rounded to 1/8 bit, for the 913,818 sequences that change the cost most. It has 2,186,673 bytes. Letters are small, and one digit stands for all digits. It holds no document, no sentence and no list of words.

## Sources

The model is a computed result. It contains information from [FineWeb-2](https://huggingface.co/datasets/HuggingFaceFW/fineweb-2) and [FineWeb](https://huggingface.co/datasets/HuggingFaceFW/fineweb), which are made available under the [Open Data Commons Attribution License (ODC-By) 1.0](https://opendatacommons.org/licenses/by/1-0/). Both data sets are published by Hugging Face. Their texts come from [Common Crawl](https://commoncrawl.org/terms-of-use).

| Data set | Version | Files | Languages | Lines |
| --- | --- | --- | --- | --- |
| `HuggingFaceFW/fineweb-2` | `af9c13333eb981300149d5ca60a8e9d659b276b9` | `data/LANGUAGE/test/000_00000.parquet` | 42 | 912,699 |
| `HuggingFaceFW/fineweb` | `9bb295ddab0e05d785b879661af7260fed5140fc` | `data/CC-MAIN-2024-10/000_00000.parquet` | English | 143,038 |

From each file the first lines of 8 to 400 characters are taken, 20 MB of them in English and 3 MB in every other language. All of the English text is counted, and the first 1.5 million characters of every other language with a fifth of its weight.

Lines taken from each language: afr_Latn 27,584, als_Latn 20,182, azj_Latn 20,093, bel_Cyrl 14,740, bul_Cyrl 12,409, cat_Latn 22,226, ces_Latn 24,242, cym_Latn 22,940, dan_Latn 24,814, deu_Latn 27,775, ekk_Latn 23,546, ell_Grek 13,273, eng_Latn 143,038, eus_Latn 22,490, fil_Latn 21,370, fin_Latn 22,653, fra_Latn 24,991, gle_Latn 27,118, glg_Latn 24,317, hrv_Latn 24,272, hun_Latn 22,916, ind_Latn 20,927, isl_Latn 23,589, ita_Latn 23,981, lit_Latn 22,268, lvs_Latn 22,503, mkd_Cyrl 12,233, mlt_Latn 25,609, nld_Latn 25,566, pol_Latn 26,074, por_Latn 22,788, ron_Latn 22,512, rus_Cyrl 14,130, slk_Latn 26,302, slv_Latn 26,879, spa_Latn 20,606, srp_Cyrl 12,683, swe_Latn 22,272, swh_Latn 20,687, tur_Latn 22,355, ukr_Cyrl 15,216, vie_Latn 16,534, zsm_Latn 23,034.

No document of a benchmark is among the sources, and no text of PDF files.

## Commands

Python 3.11 or later; the first two commands need `pyarrow`, the last one `numpy`.

```
python tools/web_text.py texts 20 eng_Latn
python tools/web_text.py texts 3 afr_Latn als_Latn azj_Latn bel_Cyrl bul_Cyrl cat_Latn ces_Latn cym_Latn dan_Latn deu_Latn ekk_Latn ell_Grek eus_Latn fil_Latn fin_Latn fra_Latn gle_Latn glg_Latn hrv_Latn hun_Latn ind_Latn isl_Latn ita_Latn lit_Latn lvs_Latn mkd_Cyrl mlt_Latn nld_Latn pol_Latn por_Latn ron_Latn rus_Cyrl slk_Latn slv_Latn spa_Latn srp_Cyrl swe_Latn swh_Latn tur_Latn ukr_Cyrl vie_Latn zsm_Latn
python tools/letter_model.py texts crates/librarian-native/src/ocr/spelling.bin
```

The counts use no random numbers.

## Test

The model was tested on printed lines of public PDF files that were blurred, thinned and compressed like scans, with the shares that the recognizer gives to each letter. The share of wrong characters falls from 0.0477 to 0.0408 on 203 lines, most of them in English, and from 0.0150 to 0.0138 on 419 lines in other languages in Latin letters, from 0.0090 to 0.0060 on 71 lines in Cyrillic and from 0.0213 to 0.0128 on 12 lines in Greek letters. An earlier model, whose English was counted in public PDF files, reached 0.0395 on the first set and 0.0145, 0.0064 and 0.0149 on the others.

## Removal

To remove the model, empty `spelling.bin`. The recognizers then decide alone. The test in `spelling.rs` needs the model.
