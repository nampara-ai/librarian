"""Additional sample for SEC transfer checks. Reuse both frozen scorers unmodified."""
import sys

import record_external as primary
import record_external_peer as peer


def main():
    primary.GROUPS.update({"orcl": ["orcl"], "transfer": ["dfin", "dvn", "man", "nov"]})
    primary.INPUTS.update({
        "orcl": (
            "1341439/000095017024075605/orcl-20240531.htm",
            "c0d365b797738f2bc272c8658415bf6671ad2254c629080ea55cbe858cf8bd77",
            "168073e0515b8ee5b8ad2ddf390282f1a02909f2f2db694b30964f1182843ef8",
        ),
        "dfin": (
            "1669811/000095017025022207/dfin-20241231.htm",
            "cacf522ece08b0ec721292aba1363fc17da62cdd4ae3354b89bf5a5656bc2c57",
            "99398086aada0739112bb3f976298687135cfd89748a71252883709512dfcbc9",
        ),
        "dvn": (
            "1090012/000095017025022844/dvn-20241231.htm",
            "29d329bf300363568db4443c99a80c65e977dd5a48f897d174fe68bef3ea0f9c",
            "084ae35bff99be0792508a0f579d96f6eed3a8942ca8448aaa2b30d8744c5f35",
        ),
        "man": (
            "871763/000095017025023186/man-20241231.htm",
            "75510540c2eed705ac3f49edeb31d89bb54cb9ae05ce90c7b127865a966aea34",
            "2c06bdbc9171735a5ae657e10c6b60056e63641396460c5e7c0b9d2c181ce17a",
        ),
        "nov": (
            "1021860/000095017025021042/nov-20241231.htm",
            "c12efd27aec408e9cddda9b9b8b83b4441c07af4425026c8cd90a9dc0f3140b5",
            "b87c5fdb62c436ee0daa3b3477bb2f3fee5ea44f023b1e5faf7c4cf641557da9",
        ),
    })
    primary.LOCK.update({
        "orcl": "41eb3ed51830138bcd76375b88c77ed76b41c0cb57dc9252addeb1a6ea2efd33",
        "transfer": "98cfc36934563c11a6ed29e8bfd1ec2ff9d79df0d455417324b71d5e0f7749db",
    })
    if sys.argv[1:2] == ["peer"]:
        del sys.argv[1]
        peer.main()
    else:
        primary.main()


if __name__ == "__main__":
    main()
