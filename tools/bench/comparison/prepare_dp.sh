#!/usr/bin/env bash
# From a clean scratch directory on Linux x86-64. Requires uv, git, curl, tar, sha256sum.
# This downloads public benchmark inputs and PDFium. It does not install OCR or structure assets.
set -euo pipefail
for f in bench engine pdfium.tgz env; do
    if [[ -e "$f" || -L "$f" ]]; then echo "Use a fresh scratch directory" >&2; exit 2; fi
done
revision=7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109
git init -q bench
git -C bench remote add origin https://github.com/opendataloader-project/opendataloader-bench.git
git -C bench sparse-checkout init --cone
git -C bench sparse-checkout set pdfs ground-truth/markdown prediction/nutrient
git -C bench fetch --depth=1 --filter=blob:none origin "$revision"
git -C bench checkout --detach "$revision"
curl --fail --location --retry 2 https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8066/pdfium-linux-x64.tgz -o pdfium.tgz
echo '0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2  pdfium.tgz' | sha256sum -c -
mkdir engine
tar -xzf pdfium.tgz -C engine
echo '7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9  engine/lib/libpdfium.so' | sha256sum -c -
uv venv --python 3.12 env
uv pip install --python env/bin/python apted==1.1.0 beautifulsoup4==4.15.0 lxml==6.2.1 rapidfuzz==4.0.1 soupsieve==4.1.6 typing-extensions==4.16.0
