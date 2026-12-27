"""USD millions, 2022 SEC sample. Reuses visible-text v2 from record_external_visible.py.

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
    "archive": [
        "arcvz",
        "arcatt",
        "arctmus",
        "arccmcsa",
        "arcdis",
        "arcnflx",
        "arcbkng",
        "arcexpe",
        "arcpypl",
        "arcintu",
        "arccvs",
        "arcunh",
        "arcci",
        "archum",
        "arcmck",
        "arccah",
    ],
}
INPUTS = {
    "arcvz": (
        "732712/000073271223000012/vz-20221231.htm",
        "d95d5e0401633fca91f13ec72ff39213d7e5c1cabeb336673339c167622b6b7f",
        "56220df951c580fadb4af9cf68896714ef30d8ad7046eecd11bd267c00559b55",
    ),
    "arcatt": (
        "732717/000073271723000011/t-20221231.htm",
        "fb4c083804cf0eb3a8dfe10c23a9a60d466051ceb13f450c742846226a9809aa",
        "b4102e929e95b5123ab6e79be05e9dd69d2ffc75d2147a552e0898a92ae5e48d",
    ),
    "arctmus": (
        "1283699/000128369923000016/tmus-20221231.htm",
        "b4059dcbd6bbf905ee1759713e2316ee103da0584255c58bc34817f4fe7c7e64",
        "3ed7fd2c1be061c65bec6fcc03ce34783ece40ae85df559fafb30e2b641c8efd",
    ),
    "arccmcsa": (
        "1166691/000116669123000010/cmcsa-20221231.htm",
        "6df2f618e162e392e9219105e718c8338245225093f62a1d207a3e5ac9765d20",
        "006810036e96f0d6dafc604c7d9b853478c4240c26e7f2e210ae453ef99ef0de",
    ),
    "arcdis": (
        "1744489/000174448922000213/dis-20221001.htm",
        "e22013057eae35d8aee45fde336a8aa4cfd190b76e3d10e5e8c6903634e2f6d1",
        "f2504730d13125f2a1d8c767c2c10bcf0a165552f569a7870df2ed3547ecf4f0",
    ),
    "arcnflx": (
        "1065280/000106528023000035/nflx-20221231.htm",
        "d4f2dc6451c8968e22a968fee826f4f8db6806a4eb99f83db7a991c3553ed8ed",
        "0ea787d1932a8d8c8554bb8aef78627de6529999d76de416128ea25cd468fa6c",
    ),
    "arcbkng": (
        "1075531/000107553123000016/bkng-20221231.htm",
        "fcd08cb889fff70487328f1471475eaa6c183b326d09c5b66a22cfa2e7379008",
        "0a6452ef8c7a4d26cddcb3711ede5523cef7dcf49c5f530d58af2e9e8968cb0f",
    ),
    "arcexpe": (
        "1324424/000132442423000007/expe-20221231.htm",
        "67c6499074befa95f15f6f15814fe23f09e791093df31707df6e5aa1c0f48f78",
        "6afc5a39965da6b09fd1d0b97b0a45992c90031f1c64308d58e9c11fecae7051",
    ),
    "arcpypl": (
        "1633917/000163391723000033/pypl-20221231.htm",
        "01b604aa02273734bb61ddfea5067edf2926e93a17d4611dc6e1e1853903edef",
        "2d196e170adb0187259335e619f470dfb71c90e765b81579f7613fe3b16b8615",
    ),
    "arcintu": (
        "896878/000089687822000028/intu-20220731.htm",
        "8ad30d8f060b21ff0aff30669f323d6c24335a390e20580241efac534c5cd633",
        "79ddac30492fce970538f9e2fcfc54d66f70958bc828146f9423e7f4353be02d",
    ),
    "arccvs": (
        "64803/000006480323000009/cvs-20221231.htm",
        "d86ea47a391c5dc3b9c363c27560b381150fd16b71e37d9eaba7388e65d67eec",
        "384b1c2352b112e8f9f32a507b76b9dd2c4d7c5544ae61d7b2e27ed82d45cb10",
    ),
    "arcunh": (
        "731766/000073176623000008/unh-20221231.htm",
        "cf578c0524a84774f61b4b0d3edc6f85319a11d8e0fbbc8541244b218780b5b0",
        "0db02cc46124467d5a8a584f8c8dfce923645a7b6c5f154cff65f9392e53655d",
    ),
    "arcci": (
        "1739940/000173994023000008/ci-20221231.htm",
        "9c484a29f9210f94bb10530b3ba3969cfef2941507dd02c22354977cfe0ef7fe",
        "aa9f00760dbb5e7214ef6dc79e91e478f8981d56f70bfe49c8a86855cb9fbd02",
    ),
    "archum": (
        "49071/000004907123000011/hum-20221231.htm",
        "7718b7cda091f56f69e72c1dac5295178ef1a24b90271644922366bf06a5a6cc",
        "6728a4be97632aa2c9193126b023def82eca1568b3c7746dd89ba9d7d077cbfe",
    ),
    "arcmck": (
        "927653/000092765322000051/mck-20220331.htm",
        "a2f783178e1751da1190d144b9fea7013a6d7dc15f22c31451d942c412a7e85a",
        "b4ed1d6c55b6ca615cb83e2b74512feed4257d9650a68f05c9f87d00992bc3c5",
    ),
    "arccah": (
        "721371/000072137122000058/cah-20220630.htm",
        "27477858565ea0d034ec766e6968790487718020d73e08814364df7e966dc581",
        "a6abbf2d010ca447b8f0af92cfbfa24f9fd8dbbc27ee02d690957ac8f3067358",
    ),
}
LOCK = {
    "archive": "012d5f26c3262ca5fec7d07b0cf05a1447e6730a919e01ab1dc862f30765f18a",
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
