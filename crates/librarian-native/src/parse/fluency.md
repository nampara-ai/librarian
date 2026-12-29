# fluency.bin

The table of letter pairs that `fluency.rs` reads. It holds how often one letter follows another in the words of 111 languages, rounded to 1/22 of a natural logarithm, and one limit for each of 20 scripts. It has 132,649 bytes. It holds no word and no sentence.

## Source

The table is a computed result. It contains information from [FineWeb-2](https://huggingface.co/datasets/HuggingFaceFW/fineweb-2), which is made available under the [Open Data Commons Attribution License (ODC-By) 1.0](https://opendatacommons.org/licenses/by/1-0/). The data set is published by Hugging Face. Its texts come from [Common Crawl](https://commoncrawl.org/terms-of-use).

| | |
| --- | --- |
| Data set | `HuggingFaceFW/fineweb-2` |
| Version | `af9c13333eb981300149d5ca60a8e9d659b276b9` |
| Files | `data/LANGUAGE/test/000_00000.parquet` for each language below |
| Lines taken | 941,740, of which the first four fifths of each language are counted |

From each file the first 1.5 MB of lines of 8 to 400 characters are taken, or all of them where the file is smaller. Each distinct word of a language counts once, a word of Latin and Cyrillic letters is written in one of the two if all its letters have the same look there, and all languages of a script count the same. The last fifth of the lines is used for tests only.

Lines taken from each language: abk_Cyrl 693, afr_Latn 13,800, als_Latn 10,606, amh_Ethi 7,337, arb_Arab 7,387, arg_Latn 2,494, asm_Beng 4,279, azj_Latn 10,283, bak_Cyrl 6,277, bel_Cyrl 7,531, ben_Beng 3,671, bos_Latn 10,847, bre_Latn 8,952, bul_Cyrl 6,234, cat_Latn 10,961, ces_Latn 12,657, che_Cyrl 4,453, chv_Cyrl 7,433, ckb_Arab 5,898, cym_Latn 11,173, dan_Latn 12,535, deu_Latn 13,743, ekk_Latn 11,837, ell_Grek 6,253, epo_Latn 13,978, eus_Latn 11,026, ewe_Latn 976, fas_Arab 6,802, fil_Latn 10,745, fin_Latn 11,118, fon_Latn 127, fra_Latn 12,120, fry_Latn 12,109, gla_Latn 11,998, gle_Latn 14,772, glg_Latn 9,954, guj_Gujr 4,160, hau_Latn 10,208, heb_Hebr 7,532, hin_Deva 4,285, hrv_Latn 12,832, hun_Latn 11,346, hye_Armn 6,319, ibo_Latn 10,477, ind_Latn 10,539, isl_Latn 12,038, ita_Latn 12,264, kan_Knda 4,089, kat_Geor 4,560, kaz_Cyrl 8,002, kbd_Cyrl 2,034, khk_Cyrl 6,681, khm_Khmr 4,044, kin_Latn 8,418, kir_Cyrl 6,809, kmr_Latn 10,347, lao_Laoo 5,754, lim_Latn 2,868, lit_Latn 10,922, lvs_Latn 10,840, mal_Mlym 3,584, mar_Deva 4,276, mkd_Cyrl 6,255, mlt_Latn 12,465, mya_Mymr 3,807, nld_Latn 12,775, nno_Latn 12,735, nob_Latn 12,533, npi_Deva 3,260, oci_Latn 10,627, ory_Orya 3,538, oss_Cyrl 14,761, pan_Guru 5,255, pbt_Arab 6,488, plt_Latn 12,240, pol_Latn 13,168, por_Latn 11,727, ron_Latn 11,502, rus_Cyrl 7,306, sah_Cyrl 7,121, sin_Sinh 4,353, slk_Latn 12,998, slv_Latn 13,568, sme_Latn 13,440, snd_Arab 9,197, som_Latn 10,323, spa_Latn 10,253, srp_Cyrl 6,597, swe_Latn 11,093, swh_Latn 10,755, tam_Taml 4,159, tat_Cyrl 6,984, tel_Telu 4,352, tgk_Cyrl 5,596, tha_Thai 4,435, tir_Ethi 5,657, tuk_Latn 10,658, tur_Latn 11,040, twi_Latn 2,394, uig_Arab 6,469, ukr_Cyrl 7,310, urd_Arab 6,372, uzn_Cyrl 5,351, uzn_Latn 10,487, vie_Latn 8,141, wln_Latn 1,969, xho_Latn 23,336, ydd_Hebr 6,798, yor_Latn 9,438, zsm_Latn 11,921, zul_Latn 10,446.

FineWeb-2 holds no English, and no English text was counted. English is judged by the other languages in Latin letters.

## Commands

Python 3.11 or later; the first command needs `pyarrow`.

```
python tools/web_text.py texts 1.5 abk_Cyrl afr_Latn als_Latn amh_Ethi arb_Arab arg_Latn asm_Beng azj_Latn bak_Cyrl bel_Cyrl ben_Beng bos_Latn bre_Latn bul_Cyrl cat_Latn ces_Latn che_Cyrl chv_Cyrl ckb_Arab cym_Latn dan_Latn deu_Latn ekk_Latn ell_Grek epo_Latn eus_Latn ewe_Latn fas_Arab fil_Latn fin_Latn fon_Latn fra_Latn fry_Latn gla_Latn gle_Latn glg_Latn guj_Gujr hau_Latn heb_Hebr hin_Deva hrv_Latn hun_Latn hye_Armn ibo_Latn ind_Latn isl_Latn ita_Latn kan_Knda kat_Geor kaz_Cyrl kbd_Cyrl khk_Cyrl khm_Khmr kin_Latn kir_Cyrl kmr_Latn lao_Laoo lim_Latn lit_Latn lvs_Latn mal_Mlym mar_Deva mkd_Cyrl mlt_Latn mya_Mymr nld_Latn nno_Latn nob_Latn npi_Deva oci_Latn ory_Orya oss_Cyrl pan_Guru pbt_Arab plt_Latn pol_Latn por_Latn ron_Latn rus_Cyrl sah_Cyrl sin_Sinh slk_Latn slv_Latn sme_Latn snd_Arab som_Latn spa_Latn srp_Cyrl swe_Latn swh_Latn tam_Taml tat_Cyrl tel_Telu tgk_Cyrl tha_Thai tir_Ethi tuk_Latn tur_Latn twi_Latn uig_Arab ukr_Cyrl urd_Arab uzn_Cyrl uzn_Latn vie_Latn wln_Latn xho_Latn ydd_Hebr yor_Latn zsm_Latn zul_Latn
python tools/letter_pairs.py count texts crates/librarian-native/src/parse/fluency.bin
python tools/letter_pairs.py test texts 60 crates/librarian-native/src/parse/fluency.bin
```

The counts use no random numbers. The passages from which the limits are set, and those that are tested, start at random places; the seed is the name of the language, for example `random.Random("deu_Latn")`.

## Test

The last command takes 60 passages of about 60 letter pairs from the last fifth of each language. Of 6,541 sound passages 7 are judged wrong; 4 of these come from a Vietnamese page that is written with letters of other alphabets on purpose. Of the same passages with a wrong character table it finds 2,996 of 3,653 with the numbers of the glyphs in place of letters, 2,400 of 3,752 with shuffled letters, 2,698 of 3,752 with each letter replaced by the next one and 1,618 of 1,669 read with the Western code page. Longer texts are judged better: with 1,000 letter pairs it finds 3,528 of 3,695 passages of the first kind.

The table was also tried on 38 languages of FineWeb-2 that it does not hold. Of 2,277 sound passages 5 were judged wrong.

## Removal

To remove the table, empty `fluency.bin`. The program then judges no font by its words, and local OCR chooses the script of a page by the scores of its models alone. The tests in `codepage.rs` and `spacing.rs` need the table.
