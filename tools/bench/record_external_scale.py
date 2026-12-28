"""USD thousands, separate 2024 SEC sample. Reuses visible-text v2 from record_external_visible.py.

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
    "thousand": [
        "medallion",
        "insperity",
        "northwest",
        "lattice",
        "olympic",
        "cohu",
        "nobility",
        "impinj",
        "nnn",
        "agree",
        "franklin",
        "hurco",
        "landstar",
        "magnachip",
        "nuskin",
        "tandy",
        "nbt",
        "lincoln",
    ],
}
INPUTS = {
    "medallion": (
        "1000209/000095017025038693/mfin-20241231.htm",
        "06d8ae2f47aa8a33dea0a6c2f1598871006bb6085359db5f990974784abf4fa1",
        "33abfbf007c1c4d3337ff06a6ca130c2da6452cfe42e9f4c551666577cc105c4",
    ),
    "insperity": (
        "1000753/000100075325000008/nsp-20241231.htm",
        "9acac7fbfb62eb1ffda8a6c3746d294d25985f35ed707ae102c51caf0b20b948",
        "e61a88818b1e298cc6173533a21e7fcee5bc7578e49ea4814856c3e99bc979c3",
    ),
    "northwest": (
        "1001385/000143774925005465/nwpx20241231_10k.htm",
        "70e8d2d72966711845a9e123ad63cea7b2f34e8dc5491ec013c82160131d2ca2",
        "eddff87664b389863cbc7bee74fb87398768436bf3cc6d849eb27f66abf7ae08",
    ),
    "lattice": (
        "855658/000143774925003987/lscc20241228_10k.htm",
        "61a170c15caa9578b6f14a327d9eacda68b13b9cd77c353267ebe5e19602f2f2",
        "b39e32c5b99484f5de9a4fd783dcb54812ad5e48121e6470b5c9daf199979b4b",
    ),
    "olympic": (
        "917470/000143774925004742/zeus20241231_10k.htm",
        "a1d115a722d8b166aeccb7dad68bd663bdf2a8c9f219dc1218015f20339b8b4b",
        "9545b6561e0f0a5d5e349e79671dc043bc54a902bb0f145629433c45c4393adb",
    ),
    "cohu": (
        "21535/000143774925004612/cohu20241228_10k.htm",
        "0ac60fd3197672e5406a119428beeab7cf1eede4bcfbf2bbe384610079d08135",
        "bee82c3c6acfe066b35af0a9c362542cdf7ee2248442394e8091b51d0ede3337",
    ),
    "nobility": (
        "72205/000095017025011000/ck0000072205-20241102.htm",
        "4a73fbd4b83e947e2372b95821f569c31e7fc463d123df7ba314fd72fa885992",
        "80e46e73626a6df1bb655147f3295f578613d2a10a89bbf497953888c7c5b5d4",
    ),
    "impinj": (
        "1114995/000095017025017077/pi-20241231.htm",
        "5a391bb75fb4b272d10db97a529617d0b0659bfe9e81fa77538d233f4d6153e8",
        "e02438ad170743282309fac202ea4c50d623b23f8abc881356faba9be0bd15b6",
    ),
    "nnn": (
        "751364/000095017025017472/nnn-20241231.htm",
        "280faf33d0183a2898109c47a915e3180ec766529fe02abf0e5e53d6e12efee8",
        "213dd733b4c29e6d24b1e47b8e5ad30bdb7e286e585d7aa2196a9211ea1873dd",
    ),
    "agree": (
        "917251/000155837025000803/adc-20241231x10k.htm",
        "11204283d4797822b4a152a855af984686b1c02fac2f8e3d68a5b5b6f1c53b50",
        "ea754473d389510ac340be8da4fa2c8377382a5a62052f2ad4de09a10f3d9e9c",
    ),
    "franklin": (
        "1031316/000155837025000806/fsp-20241231x10k.htm",
        "fd7e4fbbc0d2f4f56a869be22dc619bbadbbd66f6cca07d776efa8ef585790ad",
        "f0d51bb7d48f2d242408b7aec36a15069a8c3288fdd2cd14bdc9c1dfca1034ae",
    ),
    "hurco": (
        "315374/000155837025000129/hurc-20241031x10k.htm",
        "b3e45755d979b49fe171544c655a7fae5fb22f35c08187b0d1c2753c9976b597",
        "e460f2cd82ae26aa9e1b4a99fb69ba10e88b50450626bf7fb896ee7cf0a49531",
    ),
    "landstar": (
        "853816/000119312525033543/d874247d10k.htm",
        "6dcd1866d8840a6fd512595ab9bb716e6cdfd835474934bcc345256557492548",
        "cd0c0f31a19b1e23ffe421a844c26f5d7601ea5c2160955e07c682b9166e512c",
    ),
    "magnachip": (
        "1325702/000119312525054851/d920621d10k.htm",
        "600b167fd59153684a5722044e1ced4c191bf1fc0e85cdabb93f1783772644e0",
        "effd9420e0068811c9e199f32a7ff37aabe6c4c98fb7786802d854434184bb36",
    ),
    "nuskin": (
        "1021561/000114036125004907/ef20039018_10k.htm",
        "d2d3b0e66896607b13a7f0affb07ee9d8498cf52d6dd4196ace0af3ec25acbf2",
        "31f9006e9eee6cce1bbce3825aa0ec01494ef8eb626620f829770626d5b9914c",
    ),
    "tandy": (
        "909724/000114036125006103/ef20039035_10k.htm",
        "7fec710600b25d5f284874d80bd3e42e71eaea34938109912f1c998241196599",
        "4eb93ca466fd91f8ac447e60ac0633f9b5bcd53d6259b5242fe5258258a5d88d",
    ),
    "nbt": (
        "790359/000114036125006528/ef20039015_10k.htm",
        "109faf5ec0a788f15574b4e7eff0d9da925196a0fbf2d442cbe7dda823f4b573",
        "b2275f3d83ec859d4d161725031b3c182b158bb63f39bff88b481f0f15706761",
    ),
    "lincoln": (
        "1286613/000114036125006937/ef20039011_10k.htm",
        "3629cc49aeb1d405eaa45dcd33276c9526d097982ce649389e49c71b5956bd1f",
        "74275c493f8cad2a26314c5ea5471042b5e1971159ac6de9c5735c1b6bb79e12",
    ),
}
LOCK = {
    "thousand": "6f3de31127754edc663649668cbb1cd388be76657b1415413b161b060334a50d",
}


def register():
    primary.SCALE = "3"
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
