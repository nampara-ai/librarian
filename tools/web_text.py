"""Lines of web text in many languages, from one version each of FineWeb-2 and, for
English, FineWeb. Both are published under ODC-By 1.0.

    python tools/web_text.py FOLDER MEGABYTES LANGUAGE...

For every language, such as `deu_Latn`, the first lines of 8 to 400 characters are
written to FOLDER/LANGUAGE.txt, so many megabytes of them. A file that exists is kept.
The counted tables of the program are made from these lines. Needs pyarrow."""

import io
import pathlib
import re
import sys
import time
import unicodedata
import urllib.error
import urllib.request

HUB = "https://huggingface.co/datasets/HuggingFaceFW"
FINEWEB2 = "af9c13333eb981300149d5ca60a8e9d659b276b9"
FINEWEB = "9bb295ddab0e05d785b879661af7260fed5140fc"
ENGLISH = f"{HUB}/fineweb/resolve/{FINEWEB}/data/CC-MAIN-2024-10/000_00000.parquet"


class Remote(io.RawIOBase):
    """A file on the web that is read in parts."""

    def __init__(self, url):
        self.url, self.at = url, 0
        self.size = int(self.ask("bytes=0-0")[1].split("/")[-1])

    def ask(self, part):
        headers = {"Range": part, "User-Agent": "python"}
        for _ in range(8):
            try:
                request = urllib.request.Request(self.url, headers=headers)  # noqa: S310
                with urllib.request.urlopen(request, timeout=60) as answer:  # noqa: S310
                    time.sleep(2)
                    return answer.read(), answer.headers.get("Content-Range", "/0")
            except urllib.error.HTTPError as error:
                if error.code not in (429, 503):
                    raise
                time.sleep(60)
        raise RuntimeError("the server refuses more requests")

    def seekable(self):
        return True

    def readable(self):
        return True

    def tell(self):
        return self.at

    def seek(self, offset, whence=0):
        self.at = offset + (0, self.at, self.size)[whence]
        return self.at

    def read(self, n=-1):
        n = self.size - self.at if n < 0 else n
        data = self.ask(f"bytes={self.at}-{self.at + n - 1}")[0] if n else b""
        self.at += len(data)
        return data


def documents(language):
    import pyarrow.parquet as parquet

    url = f"{HUB}/fineweb-2/resolve/{FINEWEB2}/data/{language}/test/000_00000.parquet"
    file = parquet.ParquetFile(Remote(ENGLISH if language == "eng_Latn" else url))
    for group in range(file.num_row_groups):
        yield from file.read_row_group(group, columns=["text"]).column("text").to_pylist()


def lines(texts, most):
    size = 0
    for text in texts:
        for line in unicodedata.normalize("NFC", text).splitlines():
            line = re.sub(r"\s+", " ", line).strip()
            if 8 <= len(line) <= 400:
                yield line
                size += len(line.encode())
            if size > most:
                return


if __name__ == "__main__":
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    folder, most, *languages = sys.argv[1:]
    folder = pathlib.Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    for language in languages:
        out = folder / f"{language}.txt"
        if not out.exists():
            found = lines(documents(language), float(most) * 1e6)
            out.write_text("\n".join(found) + "\n", "utf-8")
            print(language, flush=True)
