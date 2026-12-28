"""Sealed 2024 SEC samples. Reuses visible-text v2 from record_external_visible.py.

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
    "fir": ["ko", "wmt", "tgt", "hd", "cost", "amd", "slb", "alsn", "hxl", "gnw", "arw"],
    "larch": [
        "nke",
        "ibm",
        "txn",
        "sbux",
        "chd",
        "bro",
        "utl",
        "hl",
        "bx",
        "wat",
        "ar",
        "wcn",
        "skyw",
    ],
    "spruce": [
        "hub",
        "pch",
        "nbr",
        "bi",
        "veco",
        "bpop",
        "wso",
        "jbht",
        "ful",
        "hun",
        "dan",
        "usph",
        "gnrc",
    ],
}
INPUTS = {
    "ko": (
        "21344/000002134425000011/ko-20241231.htm",
        "1735cd60d181320b98cd70065fb5f7fb244bc4bb592d5105c1c0c9eb33b9be80",
        "6d6f756a72e9305283ff14d345bc9728c2fb45037ad3ea7fe017532c19fbe89d",
    ),
    "wmt": (
        "104169/000010416924000056/wmt-20240131.htm",
        "efd52f0668770d1e05a0bfca741e816359051bcdddbba449a8d2b5e1bdf98258",
        "8aa571ba3ecc4346811bcdbc9d7f3ada9cd3ce8b8d3f3a08f8c69fda6be0da29",
    ),
    "tgt": (
        "27419/000002741924000032/tgt-20240203.htm",
        "ee09eb73a7ab33bff467521db9ea21192185880c594076e0e780b5df85a7c459",
        "fb9243ed766f365efbbaacd14bcab1283c286ae3d0d347d84411b485ff039cf4",
    ),
    "hd": (
        "354950/000035495024000062/hd-20240128.htm",
        "5eb1fa9ae6ff00d4ea74d56a94064caeeaa523aacc4c9fc3972579461f749fb0",
        "31ec7df34670bca27760f490a8794f45f76d4405cab0808f8da4ad0b3696a537",
    ),
    "cost": (
        "909832/000090983224000049/cost-20240901.htm",
        "58aec432f2da8a78de3b3a12dca041c2b7a1e588c880f5c1b788f28a64e58e62",
        "4a05f59b0c8f5f0a2831f336a8ce2c8120d4aaa4fcde0ba49b9a659f76f61829",
    ),
    "amd": (
        "2488/000000248825000012/amd-20241228.htm",
        "d7d1e324bc92f5534d1ea66ae66a305e0fc82f61f6c53a8968d7185eb3a56bc5",
        "b63b388a51640a97f83320d36febb8545ac9bd4f96f291711ee5e4b1c937fce3",
    ),
    "slb": (
        "87347/000095017025007638/slb-20241231.htm",
        "28753b4bfb574ecbd2d362a497439a46a7fa68bdffd4a027b3f2f305cba86ce8",
        "cc6a424333bb0aaf15e291a21f6c057111222c790a9a1c84d8e4e8f2e55a6296",
    ),
    "alsn": (
        "1411207/000095017025019379/alsn-20241231.htm",
        "fb5645cbd2d80bee60610a656ac13c5caff2b818a634f7407f430af954ab33e9",
        "0b14f3aae5e861c0aaf99201a0e5cda6d3f7b30e6e2caf5484d2311d9647be8f",
    ),
    "hxl": (
        "717605/000095017025014412/hxl-20241231.htm",
        "ba57aa296dd31a60268ba610287e3d6ffafe49282078454dcf020484fcb2072e",
        "f249f06396efe1c7ffa4d2f536425d2c2608ff8ad1a3b755b860086ce12b7fcb",
    ),
    "gnw": (
        "1276520/000119312525041860/d869080d10k.htm",
        "e9987d423c981de1de1e7579f1351141d8b209a4b91e57fed8eae96cf7e2e782",
        "6d63c6adfa32f57a7666de7ae0b469cfc20721c4a95465f279cc68158bb0ee9b",
    ),
    "arw": (
        "7536/000155837025000781/arw-20241231x10k.htm",
        "5ccd0fda2850eec88138ad5b490ca7aa4de1038083d5cf9400eceb83c5ca74b5",
        "968889b21b62a135aa6e35c9296cc32c5cf770ed0087f010801e73ccca760a30",
    ),
    "nke": (
        "320187/000032018724000044/nke-20240531.htm",
        "65395931e5105c0d7962533d37d61a615f2bb11b08554a34e6a71b4a202a1d20",
        "e541d24beaa0f5475261179106cfb781f1ca64b138a19d936e6d7d63ce74cab9",
    ),
    "ibm": (
        "51143/000005114325000015/ibm-20241231.htm",
        "2bc00c83780cfe04d1e0fbeefb8bdf8928e99e75dfbf53e0526ba6d2935a7fd9",
        "75d98f7164a7cd9971aa5f64b47290dfb765724ee3f0d48a4e356816355c15ae",
    ),
    "txn": (
        "97476/000009747625000007/txn-20241231.htm",
        "a14b7ad26aa76c8eff768ac3d288122b2adbea546ec8fb2e0eab1c271ded65fd",
        "a4ae7d0bf0ffc37db84accfad16ea3fe8e6b60c0a619c6052a388b4b9bc86b88",
    ),
    "sbux": (
        "829224/000082922424000057/sbux-20240929.htm",
        "09fa98932a4c99ac8c175544b60ad0d6d8104657a7525b033dc88cbecf339c01",
        "9e7546fccd7ce91a240575c4eef9df4bcc5d7608063e931576bc356b14959f99",
    ),
    "chd": (
        "313927/000095017025019801/chd-20241231.htm",
        "0b36bf0dc4e196e432ef0c5cab36c5a29e1b26f2771e0ab111a92cd7b2dbdfc7",
        "f3fb6fb04ac05cb164e80f18236f51c54170a5b41a380e4d14a60cdff27a76ba",
    ),
    "bro": (
        "79282/000095017025019039/bro-20241231.htm",
        "b80b1296e268cbb4d12858583b68ce66a797ccfb4b6c178361085a0d94c2c983",
        "831f129f7ccf9b93e5131f50104195598dac84c332a2ed08d84dd94e17c33030",
    ),
    "utl": (
        "755001/000095017025017154/utl-20241231.htm",
        "c9fd6b9d52c640515ff0e9abd3078f6447ef17e924bba1b06e77db0d332c7035",
        "047c433be785e93406f5b0468fa34d660ff978c13ba0a0fd57e90605dab0867b",
    ),
    "hl": (
        "719413/000095017025019955/hl-20241231.htm",
        "84a67f96c11001f6abb6792dad6588e06041beb9a3e9fc9e3feddeb26fd2082a",
        "647bfe54d015c5b5b534e670f86303c563af7b809631374b2e608295c0715b7e",
    ),
    "bx": (
        "1393818/000119312525042469/d912273d10k.htm",
        "2e57d5173d5682dae4ba2c88e136621b815ec9a25d067a446955435af75cdc2a",
        "6a7438198b477a2265784a7af385a268c61008f4863d8ec0de0dd4529644f74f",
    ),
    "wat": (
        "1000697/000119312525034579/d791800d10k.htm",
        "2f17f2f8644a43b06a1023e48a5feaddc1f9119ea41f25b5e13e215b3b0b7e44",
        "403bfd84df8d971345039fc3e72786766ff4b691fa0f0d138b3f19e098c18f34",
    ),
    "ar": (
        "1433270/000155837025000864/ar-20241231x10k.htm",
        "50f13be6ed64d888e03eb1d557544e133ca2c880ad2cbd64ce3aca6d7d80bac7",
        "a5d7f0cd6f3709ab84991ab3d811957431b4ef7190880bec48e8189b4b95caaf",
    ),
    "wcn": (
        "1318220/000155837025000893/wcn-20241231x10k.htm",
        "1d15c7f757fe46d32f3529f5f790f2437c55c3fbd17f5ac0e1a405e7e63b5df6",
        "536b31a71bd656077e19986a72c9550e9951feea33083fbd92f46979251ca68b",
    ),
    "skyw": (
        "793733/000155837025000943/skyw-20241231x10k.htm",
        "6f2938caf274be1368b86ac6829d559c394518b1e806c23f56dfa141a9df294d",
        "7edd7eb6bd5182c555ed11387949db7e357e9ab32b46e90eac8c12f2e11b9fe2",
    ),
    "hub": (
        "1404655/000095017025018873/hubs-20241231.htm",
        "7153e2dba350f08648df75378ec254932f02b5f1cdae67adddfa80ac75ccc8d7",
        "d08e0c7ce0c9fc17d7ad853a767d28c6af42905cf17cc260184161cc1fad67c3",
    ),
    "pch": (
        "1338749/000095017025019711/pch-20241231.htm",
        "a8ef7cc59afc2f9fd49bffd3ca4c6203ff9e36560a106b760a52eb6fcbf5ff11",
        "9fb4acf2d2d379a58a4140072644e6ce39567ee847cd9108609734ddc6285fe1",
    ),
    "nbr": (
        "1163739/000155837025000926/nbr-20241231x10k.htm",
        "bf68a77a24a7d9f9dbabfde67e9cebc703704a2f6739f26368bb4f0f44b56a76",
        "e9e5b5ba6b4485514226650651143eeb6fb6db8e9db2be7cee31e0bbfba67f1c",
    ),
    "bi": (
        "1265131/000155837025001023/hth-20241231x10k.htm",
        "e4afe36647baa10a907b797512563e3933392d0c85b410b8a425f2b2739b67e5",
        "1d4947bc8a1ae46885cd0c45271b6015fe225da13f8ad1f15b4803fd6e642c7b",
    ),
    "veco": (
        "103145/000155837025001001/veco-20241231x10k.htm",
        "0f9ce8354971fbb3fcd49af736a806a07c119e9e15d76ff4da70ea89d9d3755f",
        "b7ab354b5c8954759ce4737acb7fb2a4658dabaaede67ab5c0a276019cde8572",
    ),
    "bpop": (
        "763901/000119312525043848/d924089d10k.htm",
        "0f86fced3071bde255545a5bc3f7b329bc66f1386850b6132bf1d9c2f8aab446",
        "eed72efd3efb29ff5de82db292e22cd9892bcb9ac1cf2338b50bcd9b27c03800",
    ),
    "wso": (
        "105016/000119312525041730/d898605d10k.htm",
        "4506e14c8125877ec0c57df362f040f56c394e0ad03cd48d77020757ce511faf",
        "d341a90f371a6de24b8adab2f53fceb78f9999f4f19398dd3f8cafea14703b62",
    ),
    "jbht": (
        "728535/000143774925004736/jbht20241231d_10k.htm",
        "02a1e0305b16dfc2c8ceec5876da6a1b8eac9f32d4e636050ef7391a11beb16e",
        "5c74db9ca2c6476f12de15ef3c35aa6c0944ef2c1269505e9c3ac1598bfbce79",
    ),
    "ful": (
        "39368/000143774925001699/ful20241025_10k.htm",
        "ada2438099cffc65fa5c99b96e2087997af8955fa1b9ef297e5c9d9b09b7ce51",
        "80f891a09a639a8374399fd4eecd078e518b59d4cc43f0258fe7444c0c8d6f8d",
    ),
    "hun": (
        "1307954/000143774925004205/hun20241231_10k.htm",
        "ae1d8731bfaeca3d6ffe6eb772f69c1cefad8cc48f539d90efbe20f71fe18d82",
        "6cae0a3d88b2a77708057f5574cf2e3d262ecdc065805270795497c8a87545fe",
    ),
    "dan": (
        "26780/000143774925004554/dan20241231_10k.htm",
        "78dce4cc94e9543e270a708959d77655be65c34e98ba5d08848b0dfefc8b3917",
        "bc8494dd1b50b6bd87d4a7c0fc67eb4a70c81e538e324a2f14238d52822f0ea0",
    ),
    "usph": (
        "885978/000114036125006750/ef20039045_10k.htm",
        "d6d1dcab24c95450b5d5a3fb121202ace4bbf81a7ba3471dddf8d937daad7dd1",
        "96b1dd49fd91f96fed57ca43aac6a49d12a7c43a90e716bb7083bcc7d3507b82",
    ),
    "gnrc": (
        "1474735/000143774925004353/gnrc20241231_10k.htm",
        "69cace0f81977f0477bd3789d529188ee4353c0e11f810d4a4972f3a46a0aad3",
        "a9da758ff600d7be9c1b3bab3e58c33a7bec794c712a4c6c6c14d42fe20bceab",
    ),
}
LOCK = {
    "fir": "848462b75258b6f2577003cad7c2fea4ce41c495f83b72244b67d5235c73036d",
    "larch": "4f23280c1e10d318b726d95392037c9dfe408b6d73628a1bb1f2400b0638a9b2",
    "spruce": "259b92c9abba7c39f076091eec2d44100fedc149123e1d73f5904a8f458a2d85",
}


def register():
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
