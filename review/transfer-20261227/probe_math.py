"""Measure supplementary-plane decoding using the supplied local PDFium and Poppler.

Usage: python3 probe_math.py /path/to/libpdfium.so /path/to/paper.pdf
Only aggregate counts leave this process. Run as a standalone process.
"""
import argparse
from collections import Counter
import ctypes as ct
import os
import subprocess


def main(library, document):
    pdfium = ct.CDLL(library)
    ptr = ct.c_void_p
    integer = ct.c_int

    def bind(name, result, *args):
        fn = getattr(pdfium, name)
        fn.restype = result
        fn.argtypes = args
        return fn

    bind("FPDF_InitLibrary", None)()
    pdf = bind("FPDF_LoadDocument", ptr, ct.c_char_p, ct.c_char_p)(os.fsencode(document), None)
    if not pdf:
        raise ValueError("Unable to load document")
    count = bind("FPDF_GetPageCount", integer, ptr)
    load = bind("FPDF_LoadPage", ptr, ptr, integer)
    extract = bind("FPDFText_LoadPage", ptr, ptr)
    length = bind("FPDFText_CountChars", integer, ptr)
    value = bind("FPDFText_GetUnicode", ct.c_uint, ptr, integer)
    close_text = bind("FPDFText_ClosePage", None, ptr)
    close_page = bind("FPDF_ClosePage", None, ptr)
    total = Counter()
    for index in range(count(pdf)):
        page = load(pdf, index)
        if not page:
            raise ValueError("Page load failed")
        text = extract(page)
        if not text:
            raise ValueError("Text load failed")
        codes = [value(text, k) for k in range(length(text))]
        close_text(text)
        close_page(page)
        pairs = [0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                 for hi, lo in zip(codes, codes[1:])
                 if 0xD800 <= hi <= 0xDBFF and 0xDC00 <= lo <= 0xDFFF]
        units = sum(0xD800 <= c <= 0xDFFF for c in codes)
        total.update(pairs)
        print(index + 1, "units", units, "pairs", len(pairs), "U+FFFD", codes.count(0xFFFD))
    bind("FPDF_CloseDocument", None, ptr)(pdf)
    bind("FPDF_DestroyLibrary", None)()
    raw = subprocess.check_output(["pdftotext", "-layout", document, "-"]).decode()
    reference = Counter(ord(c) for c in raw if ord(c) > 0xFFFF)
    print("Pairs", sum(total.values()), "Poppler supplementary", sum(reference.values()))
    print("Histogram agreement", total == reference)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library")
    parser.add_argument("document")
    main(**vars(parser.parse_args()))
