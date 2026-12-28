# Scientific PDF regression cases

Kepler's two contributed documents are stored unchanged. Each retains its original attribution and licensing terms.

* **A** [Healing Unlocks Deep Cross-Layer KV Cache Compression](pdfs/2612.15818.pdf), Denys Ruban, Sukhbinder Singh and Román Orús. [arXiv record](https://arxiv.org/abs/2612.15818). The selected tables span pages 7, 18 and 20.
* **B** [The 2KB Token: Attending Directly to a Shared Cross-Layer KV Cache](pdfs/2612.40502.pdf), Lucian Bicsi. [arXiv record](https://arxiv.org/abs/2612.40502). The selected tables span pages 7, 9 and 10.

Run `sha256sum -c SHA256SUMS` in this folder before replay. Give the parser only the PDFs. The scorer consumes the frozen [answers](truth.json). A separate [audit](scopes.json) corrects the page 7 KIVI-2 average in B from 56.52 to 56.62 and restricts repeated labels to the printed table. These audit regions depend on a human identifying the relevant table. Keep them out of the parser.

These are regression inputs after disclosure. Reserve fresh documents from different publishing systems for future acceptance. See the [results](../results/scientific-audit.json) and [reproduction guide](../RUN.md).
