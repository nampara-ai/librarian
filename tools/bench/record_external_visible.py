"""Additional SEC sample. Switch --visible strips ZERO WIDTH SPACE in labels for both sides."""
import sys

import record_external as primary
import record_external_cached as cached
import record_external_peer as peer

GROUPS = {"wm": ["wm"], "bridge": ["oi", "aph", "wts", "ball"], "additional": ["teva"]}
INPUTS = {
    "wm": (
        "823768/000155837025001132/wm-20241231x10k.htm",
        "ff42cf32192a01d8d8c0c6e9d44dd0a326ad57c35dc5ff923e320465907bd7a4",
        "72da17553dbdc97080752417c085c227dc77355143090efd849e4103e3629866",
    ),
    "oi": (
        "812074/000155837025000868/oi-20241231x10k.htm",
        "0ffabecb5f9fde0be360889c4c95fce37696d7346eaadb1cc8d801ddf8b49583",
        "976d7c68f6ff7c6b6d2904e8ec10586935d05dbca0c9356b8383fa40cbc9212f",
    ),
    "aph": (
        "820313/000155837025000714/aph-20241231x10k.htm",
        "a06a02a7c30f61d2fd7d2b80d0304ed1a662bf6af3e12972db4a46a067f3aad1",
        "7eff5fa507b5ced9ea6717e0cbdd050ff300260c3189062fcbf12b099e3a67d9",
    ),
    "wts": (
        "795403/000155837025001102/wts-20241231x10k.htm",
        "181a8cc31f335e1730c90386b7dc3d99016d4f85c4f700c6d487a3b965952192",
        "83aae66b6576941732cec0f45cd23e8ca1b08d46766cb04e3caaebce655b43b4",
    ),
    "ball": (
        "9389/000155837025001190/ball-20241231x10k.htm",
        "06b60a0103513d9e9d709966ebdc9dfc055b9e0820af5aabe14898c79a7a59f1",
        "058ffd5b131f4909a8889129231ac5272c2de53261192059b256865829a1f6c9",
    ),
    "teva": (
        "818686/000119312525020826/d865574d10k.htm",
        "011cfe7fc47a3c0472c5fc1cb00536641d7b688163eae681bba98be803c7447c",
        "e206d7794b9798236ff595b388249bc3bd6a9c657fbd8a3622917c3051b03069",
    ),
}
ORIGINAL = {
    "wm": "9aa7a13497cadcafcbf03e9443ebfda31f2fe7283bdc1224b0b5d4c993f5b5c4",
    "bridge": "93df819ca18dc08f5b8cd2f978e8b2c598a745ad4d35cd1f52b4883258507756",
    "additional": "141d36400342d35e46df374a6ca009723ed53a9a15ad692e1ceae32da7bda679",
}
VISIBLE = {
    "wm": "1d9bf87f9daca2ca095f79df7691bdae83bfc1daf1c72998110a9be37a9e2019",
    "bridge": "97f114eb02e118bd90aa25f060287ed295feb4a908ae426a5e90f03d68f10e2c",
    "additional": "141d36400342d35e46df374a6ca009723ed53a9a15ad692e1ceae32da7bda679",
}
_normalize = primary.norm


def visible(value):
    return _normalize(value).replace("\u200b", "")


def main():
    primary.GROUPS.update(GROUPS)
    primary.INPUTS.update(INPUTS)
    if sys.argv[1:2] == ["--visible"]:
        del sys.argv[1]
        primary.norm = peer.norm = visible
        primary.LOCK.update(VISIBLE)
    else:
        primary.LOCK.update(ORIGINAL)
    if sys.argv[1:2] == ["cached"]:
        del sys.argv[1]
        cached.main()
    elif sys.argv[1:2] == ["peer"]:
        del sys.argv[1]
        peer.main()
    else:
        primary.main()


if __name__ == "__main__":
    main()
