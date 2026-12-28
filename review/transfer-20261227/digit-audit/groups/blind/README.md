# Fresh matched tables with grouped headers

Four one-page designs each have a clean and a shifted text layer. Each table uses horizontal rules and a centered label spanning each parent group. The next row names the row-label column and each numeric leaf. Blank amounts are left unprinted. The same original values and positions appear in both arms.

| Key | Face | Parent spans | Numeric positions | Blank | Printed digits mapped to |
|---|---|---|---:|---:|---|
| g01 | Helvetica | 2, 3 | 25 | 3 | A through J |
| g02 | Times-Roman | 3, 2, 2 | 49 | 4 | a through j |
| g03 | Courier | 2, 2, 2 | 36 | 3 | I through R |
| g04 | Helvetica-Bold | 2, 2 | 36 | 3 | h through q |

Each arm has 27 data rows, 146 numeric positions, 133 populated cells and 13 blanks. There are 22 numeric leaf columns and 10 parent groups. Two tables use comma-grouped decimals and two use counts. Parent labels and leaf headers are single words. Leaf headings alternate between centered and right-aligned designs. Every digit uses one constant ASCII shift per face in the altered arm. Punctuation and text labels retain their Unicode metadata. The geometry, font, headers, data and rules are fixed within each pair. Results describe these four constructed layouts, with face and geometry varying together.

Generate from a fresh scratch directory with assertions enabled, Python 3.12.16, PyMuPDF 1.26.6 and pdftoppm 26.05.0. Set E to the folder containing this script.

```sh
python3 "$E/generate.py" corpus
```

The generator checks each expected word at its authored position, confirms the page count, and requires each pair to rasterize identically in both MuPDF and Poppler at 144 dpi grayscale. Two generations produced byte-identical files. The locked truth.json SHA-256 is da95150c385d764a80a2cb8f2101fe4d49ab07def53369da0659387e74231266.

The key for both gXX-clean.pdf and gXX-shift.pdf is gXX. In truth.json, headings and spans cover numeric columns. Labels starts with the row-label heading. Each row starts with its row label and uses empty strings for blanks. Give the reader just the pdfs directory. This panel was authored independently of the implementation and prior synthetic results.
