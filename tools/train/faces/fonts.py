"""Fetch the typefaces for pages.py from the npm packages of Fontsource.

usage: fonts.py --out FOLDER [NAME...]

Without names the families below are fetched, in the versions given there. Only
the four Latin files (regular, italic, bold, bold italic) and the license are
kept. A package under another license than OFL-1.1, Apache-2.0 or UFL-1.0, or
one that does not match its checksum in the registry, is refused. FOLDER/list.tsv
names the version and the license of each family.
"""
import argparse
import base64
import hashlib
import io
import json
import re
import tarfile
import urllib.request
from pathlib import Path

LICENSES = {"OFL-1.1", "Apache-2.0", "UFL-1.0"}
FAMILIES = """
albert-sans@6.0.0 alegreya@6.0.1 alegreya-sans@6.0.1 anonymous-pro@6.0.0 archivo@6.0.1 archivo-narrow@6.0.1 arimo@6.0.1 arvo@6.0.0 asap@6.0.1
atkinson-hyperlegible@6.0.0 barlow@6.0.1 barlow-condensed@6.0.1 bitter@6.0.1 bodoni-moda@6.0.0 cabin@6.0.1 caladea@6.0.1 carlito@6.0.1 comic-
neue@6.0.0 cormorant-garamond@6.0.1 courier-prime@6.0.0 cousine@6.0.1 crimson-pro@6.0.1 crimson-text@6.0.1 cuprum@6.0.1 dm-sans@6.0.0 eb-
garamond@6.0.1 economica@6.0.0 epilogue@6.0.1 exo-2@6.0.1 faustina@6.0.1 figtree@6.0.0 fira-sans@6.0.1 fira-sans-condensed@6.0.1 gelasio@6.0.1
gentium-book-plus@6.0.1 gfs-neohellenic@6.0.1 ibm-plex-mono@6.0.1 ibm-plex-sans@6.0.1 ibm-plex-serif@6.0.1 inter@6.0.1 istok-web@6.0.1 josefin-
sans@6.0.1 josefin-slab@6.0.0 jost@6.0.0 karla@6.0.0 lato@6.0.1 libertinus-serif@6.0.1 libre-baskerville@6.0.1 libre-bodoni@6.0.1 libre-caslon-
text@6.0.0 libre-franklin@6.0.1 literata@6.0.1 lobster-two@6.0.0 lora@6.0.1 manuale@6.0.1 merriweather@6.0.1 montserrat@6.0.1 mulish@6.0.1
newsreader@6.0.1 noticia-text@6.0.1 noto-sans@6.0.1 noto-serif@6.0.1 nunito@6.0.1 nunito-sans@6.0.1 open-sans@6.0.1 overpass@6.0.1 philosopher@6.0.1
playfair-display@6.0.1 poppins@6.0.0 pt-sans@6.0.0 pt-serif@6.0.0 public-sans@6.0.1 puritan@6.0.0 raleway@6.0.1 red-hat-text@6.0.0 roboto@6.0.1
roboto-condensed@6.0.1 roboto-mono@6.0.1 rokkitt@6.0.1 rubik@6.0.0 scada@6.0.0 sofia-sans@6.0.0 source-code-pro@6.0.2 source-sans-3@6.0.1 source-
serif-4@6.0.1 space-mono@6.0.1 spectral@6.0.1 stix-two-text@6.0.1 taviraj@6.0.1 tinos@6.0.1 titillium-web@6.0.0 trirong@6.0.1 ubuntu@6.0.0
urbanist@6.0.1 vollkorn@6.0.1 work-sans@6.0.1 zilla-slab@6.0.0
""".split()


def get(address):
    with urllib.request.urlopen(address, timeout=60) as reply:
        return reply.read()


def fetch(name, version, folder):
    about = json.loads(get(f"https://registry.npmjs.org/@fontsource/{name}/{version or 'latest'}"))
    if about["license"] not in LICENSES:
        raise SystemExit(f"{name}: license {about['license']} is not on the list")
    data = get(about["dist"]["tarball"])
    kind, _, digest = about["dist"]["integrity"].partition("-")
    if base64.b64encode(hashlib.new(kind, data).digest()).decode() != digest:
        raise SystemExit(f"{name}: the package does not match its checksum")
    wanted = re.compile(rf"package/(LICENSE.*|files/{re.escape(name)}-latin-[47]00-(?:normal|italic)\.woff2)")
    (folder / name).mkdir(parents=True, exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(data)) as package:
        for member in package.getmembers():
            if member.isfile() and wanted.fullmatch(member.name):
                (folder / name / Path(member.name).name).write_bytes(package.extractfile(member).read())
    return about["version"], about["license"]


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("names", nargs="*")
    options.add_argument("--out", type=Path, required=True)
    options = options.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    with open(options.out / "list.tsv", "w", encoding="utf-8") as table:
        for entry in options.names or FAMILIES:
            name, _, version = entry.partition("@")
            version, license = fetch(name, version, options.out)
            table.write(f"{name}\t{version}\t{license}\n")
            table.flush()


if __name__ == "__main__":
    main()
