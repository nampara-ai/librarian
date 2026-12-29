# letters.bin

The table of letter pairs that `letters.rs` reads. It holds the cost of a letter after another in 51 languages, rounded to 1/12 bit, and the letters of each language. It is compressed with zlib and has 115,247 bytes. It holds no word and no sentence.

## Source

The table is computed from the language profiles of [langdetect](https://github.com/Mimino666/langdetect) 1.0.9, copyright 2014–2015 Michal Danilak, a port of the language-detection library by Nakatani Shuyo, copyright 2010–2014 Cybozu Labs, Inc. The files `LICENSE` and `NOTICE` of the package name the Apache License 2.0. The field `license` of its `setup.py` says MIT. This project follows the license files.

| | |
| --- | --- |
| Package | `langdetect-1.0.9.tar.gz` from PyPI |
| SHA-256 | `cbc1fef89f8d062739774bd51eda3da3274006b3661d199c2655f6b3f6d605a0` |
| Files | `langdetect/profiles/`, 55 languages |

A profile holds how often single letters and sequences of two and three letters occur in a language. The profiles of Japanese, Korean and Chinese are left out.

## Command

```
python tools/profile_pairs.py langdetect-1.0.9/langdetect/profiles crates/librarian-native/src/parse/cipher/letters.bin
```

The command makes the same file again, byte for byte. It uses no random numbers.
