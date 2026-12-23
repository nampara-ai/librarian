# English spelling evidence

The 6of12 and 2of12 lists are from Alan Beale's [12dicts 6.0.2](https://wordlist.aspell.net/12dicts/). The author released these two lists into the public domain. See the [author's documentation](https://wordlist.aspell.net/12dicts-readme/). No AGID-dependent files are included.

The [upstream archive](https://sourceforge.net/projects/wordlist/files/12Dicts/6.0/12dicts-6.0.2.zip/download) has SHA-256 `64ac1d35acb66b550c7ebc56e080b62e0bad8f5984d72059dc2e05ac48780e52`. The two files under `American/` were filtered to whole lines matching `([a-z]{2,32})[=+#^~<]*`. Only the first capture was retained, deduplicated and sorted as ASCII with LF endings and a final line break. This gives 28,035 entries in 6of12 and 39,555 entries in 2of12. Neither file is a frequency ranking or a list of names.
