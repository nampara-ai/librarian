#!/usr/bin/env python3
"""Make a small PDF of two pages and sign it with a key made for the purpose.

    signed_pdf.py OUT.pdf

Needs the openssl program. The key is thrown away.
"""
import hashlib, os, subprocess, sys, tempfile

ROOM = 2400

def made():
    texts = [b"BT /F 12 Tf 40 150 Td (The rent is 1,250.00 a month.) Tj ET",
             b"BT /F 12 Tf 40 150 Td (Signed by both parties.) Tj ET"]
    objects = [b"<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[8 0 R]/SigFlags 3>>>>",
               b"<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>",
               b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]/Contents 5 0 R/Resources<</Font<</F 7 0 R>>>>>>",
               b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]/Contents 6 0 R/Resources<</Font<</F 7 0 R>>>>/Annots[8 0 R]>>"]
    objects += [b"<</Length %d>>\nstream\n%s\nendstream" % (len(t), t) for t in texts]
    objects += [b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>",
                b"<</Type/Annot/Subtype/Widget/FT/Sig/T(S)/F 132/Rect[0 0 0 0]/P 4 0 R/V 9 0 R>>",
                b"<</Type/Sig/Filter/Adobe.PPKLite/SubFilter/adbe.pkcs7.detached/M(D:20260301090000+01'00')"
                b"/ByteRange[0 %s]/Contents<%s>>>" % (b" " * 30, b"0" * ROOM)]
    data, places = b"%PDF-1.7\n", []
    for number, body in enumerate(objects, 1):
        places.append(len(data))
        data += b"%d 0 obj\n%s\nendobj\n" % (number, body)
    start = len(data)
    data += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    data += b"".join(b"%010d 00000 n \n" % place for place in places)
    return data + b"trailer\n<</Size %d/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n" % (len(objects) + 1, start)

def signed(data):
    first = data.index(b"/Contents<0") + 9
    after = first + ROOM + 2
    spot = data.index(b"/ByteRange[0 ") + 13
    ranges = b"%d %d %d" % (first, after, len(data) - after)
    data = data[:spot] + ranges.ljust(30) + data[spot + 30:]
    with tempfile.TemporaryDirectory() as folder:
        at = lambda name: os.path.join(folder, name)
        run = lambda *words: subprocess.run(["openssl", *words], check=True, capture_output=True)
        run("req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-keyout", at("key"),
            "-out", at("cert"), "-days", "3650", "-subj", "/O=Example Office/CN=Test Signer")
        with open(at("part"), "wb") as out:
            out.write(data[:first] + data[after:])
        run("cms", "-sign", "-binary", "-in", at("part"), "-signer", at("cert"), "-inkey", at("key"),
            "-md", "sha256", "-outform", "DER", "-out", at("message"))
        with open(at("message"), "rb") as made:
            message = made.read().hex().encode()
    assert len(message) <= ROOM, len(message)
    return data[:first + 1] + message.ljust(ROOM, b"0") + data[after - 1:]

if __name__ == "__main__":
    with open(sys.argv[1], "wb") as out:
        out.write(signed(made()))
