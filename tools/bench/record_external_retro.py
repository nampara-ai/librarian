"""USD millions, 2023 SEC sample. Reuses visible-text v2 from record_external_visible.py.

Run sources GROUP for input URLs. From a private working directory containing
the original HTML and workbook files, run prepare GROUP. Parse GROUP/input
with the pinned parser, then run pair GROUP with --first, --second and --peer.
See the accompanying report for exact versions and the scope of the tests.
"""

import sys

import record_external as primary
import record_external_pair as pair
import record_external_peer as peer
from record_external_visible import visible

GROUPS = {
    "retro": [
        "pfe",
        "jnj",
        "mrk",
        "lly",
        "abbv",
        "pep",
        "pg",
        "cat",
        "de",
        "hon",
        "rtx",
        "lmt",
        "noc",
        "csco",
        "qcom",
        "intc",
        "ual",
        "dal",
        "ups",
    ],
}
INPUTS = {
    "pfe": (
        "78003/000007800324000039/pfe-20231231.htm",
        "f3a4348a5d9adbe2255a8d914254e9b5f7ba9e664d2920dffc35532d03b3b876",
        "9f773336f2c4eb92bc4ff8320b30f10a8b8f4386072c2549a850b60c1d725df2",
    ),
    "jnj": (
        "200406/000020040624000013/jnj-20231231.htm",
        "fbb6cc4ba9b09bac41d03ce25fc2649c19951c9dbbd15c7d5b81303980406923",
        "0d212060971be86d818ccd41062d6aa256e3795bfe832324c099f0e0600e7fa4",
    ),
    "mrk": (
        "310158/000162828024006850/mrk-20231231.htm",
        "0a1ddc0fde9ff1cae9959ea5fee0ee5deb6a13ed4c19816f739add4bf08fe362",
        "122d2c68d3f466f17cdfce1ed37e0e81514a6ea7a94e5608e9bfd5b9d1688b2a",
    ),
    "lly": (
        "59478/000005947824000065/lly-20231231.htm",
        "0a4f4ffc91b46195ae530e2356c393bd22c7fbe419009a9d11c8e4c5e6cceb72",
        "2e411b21c51a6c491bed32cc92dd4f7b045e640888109616717472db10c4000b",
    ),
    "abbv": (
        "1551152/000155115224000011/abbv-20231231.htm",
        "d39461716d83a43df9fc0ba13427361a25a64aeb0df99669f075a4e8600b8a18",
        "453d98630442cbd6a942fa234e2c614072308a4e8801ea7e6d27b0daf28051b8",
    ),
    "pep": (
        "77476/000007747624000008/pep-20231230.htm",
        "1e7a5690a7ccd356cab08eaac61d0d506894259272506fd9d22c2cdbba80d4e1",
        "8bba70258e557bce7398328d28623664f86e8b8d9f8aa5437f78ecc58b30de02",
    ),
    "pg": (
        "80424/000008042423000073/pg-20230630.htm",
        "a8fe909980f2b293cce1576b5f499e1487e4438c2eb7aa160ea09be5b0d172e0",
        "d86cebfdde14352e673e1c308db9134cd3e26e2f764d03c7b029f57fd7a015a3",
    ),
    "cat": (
        "18230/000001823024000009/cat-20231231.htm",
        "b0417b8c7a268ff34d76eaaeaabd445abdcd643fc359ae05c8f1115611a3542d",
        "4fb76f376e2027766d7afe774d09b355b8dee89b7135e2ccbbed41986cd9231f",
    ),
    "de": (
        "315189/000155837023019812/de-20231029x10k.htm",
        "1b7678c4bf80c9337986f666268d8a4e8f958e5720d2148223dd57d0472b2c38",
        "193f0d9402a2fb7a55e80b4d92a6bc707833494c0cfbd9e22ee5ec18ded5697b",
    ),
    "hon": (
        "773840/000077384024000014/hon-20231231.htm",
        "842cc6d82c92935afadd499c3c7c409f8052712d5675a3f1fbc58aab9584bc22",
        "b0d373d10f266b9818d560c04ae4daf3f30b2df3b827f1b993ae3b5f09c705a9",
    ),
    "rtx": (
        "101829/000010182924000008/rtx-20231231.htm",
        "653e6993c84dfbcf447849fa08f62be2a5e9bc6f48d76c82034575c3e5965418",
        "30df1b7608f7635b1b25b9fcb84dd9c59641a23f28b0061031afa33a51aefef5",
    ),
    "lmt": (
        "936468/000093646824000010/lmt-20231231.htm",
        "dcca141ed4059c24de9ff82449a73c56cf196d353e848e7778ebec0775ca930b",
        "ab116990af962ba8b4b991abf3ac6be9dbb1d64cb7c752579fc3e240fff1a7b3",
    ),
    "noc": (
        "1133421/000113342124000006/noc-20231231.htm",
        "efdcc4ff7f826f16c35c95a7b7c34530baffd24c2e3995c327541d6cd9cfd2f6",
        "d4591bebe1280d3b3105f7b146e6be0895e2989481ea66369c61051feda345a6",
    ),
    "csco": (
        "858877/000085887723000023/csco-20230729.htm",
        "b24e0c841faf0528642a47567eb1df8f479f86d0a685dfc6043e01759eba9598",
        "a794164403ba87284a8899c9bd31d6e1a146532ade9db39a4f0ac6b9a7de4081",
    ),
    "qcom": (
        "804328/000080432823000055/qcom-20230924.htm",
        "db7b6d391b0da50897cc8361bb874d2f9fca2f4ce2100c55f5e3fdf75f81c5b3",
        "1984c24ad692c19db1a387cb2438a4181c6d35ef0e361cd9a3df558bcd8042aa",
    ),
    "intc": (
        "50863/000005086324000010/intc-20231230.htm",
        "52fe6779f7462fbd840ad13f9b76247eb0b971dde688f927547947da3b590705",
        "e7fcfec72a0cb825430fed524ceec7ab68c529d3698c5bad1a84ab872137b94f",
    ),
    "ual": (
        "100517/000010051724000027/ual-20231231.htm",
        "206b9760c68a128ff64e739c4643a14bcd1fb3080786caaac9f1dff9e9484f19",
        "6d056b6a11175c3f11d7df4e5429df24df75e55df4c38012713087af1c47669c",
    ),
    "dal": (
        "27904/000002790424000003/dal-20231231.htm",
        "c7c0c82b1344a757068870ed02198bc37e8676bf559aff955f28bfbcbf366e0c",
        "4e35fd529342ba38eab37f7b04c1153b6188aeceadced63e4738b9e47c5a3a5c",
    ),
    "ups": (
        "1090727/000109072724000008/ups-20231231.htm",
        "eb61f86981b41dd659f36881e6bfb05b10710855f6c74af83e1c331a24128353",
        "27626a3ff0ed27cb1172b07db2968886f885e04563a8eaff0900bf459f16b5a2",
    ),
}
LOCK = {
    "retro": "e1197604f3f2bde7818aee46a1d5dce54d74ccb07ecf45643627f9a1023123cc",
}


def register():
    primary.SCALE = "6"
    primary.LOCK.clear()
    primary.GROUPS.clear()
    primary.GROUPS.update(GROUPS)
    primary.INPUTS.update(INPUTS)
    primary.LOCK.update(LOCK)
    primary.norm = peer.norm = visible


if __name__ == "__main__":
    register()
    if sys.argv[1:2] == ["pair"]:
        del sys.argv[1]
        pair.main()
    else:
        primary.main()
