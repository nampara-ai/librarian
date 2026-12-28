# Independent challenge to the first painted-cell reader

[Measured controls](bands-audit.json) · [Harness](../../../tools/bench/forensic_recovery11/test_bands.py)

The initial implementation (SHA-256 f720a13c4ee7824832b3389f9c423d96292ed13663f6a2f796cd180013cbe1de) uses repeated cell fills and a second word stream to confirm labels and numbers on different baselines. It accepted the three clean h4 amounts and two clean r6 amounts. Both examples belong to the same issuer family and are development controls.

## Native input changes

The harness created three altered copies per PDF and replayed all six through the pinned Fast and records binaries. The original documents remained intact. Source bytes were checked against each regeneration and lookup used the resulting printed address.

An opaque white fill covered the complete candidate band. The harness rendered each interior at three times scale, inset by one point. Every grayscale sample was 255, including 155,852 samples in h4 and 115,056 in r6. The original recovery algorithm withheld the h4 row. It cleared both amounts in r6. An addressed lookup returned the two covered values under their original years. The underlying PDF word objects and original background geometry survived the overpaint. This provides direct evidence that matching text streams and fill geometry alone cannot establish final visibility. The experiment concerns generated overpainting of public source material. It makes no claim about removal of source text by secure redaction tools.

A second challenge placed a solid three-point black separator between the label and figures. A third placed a four-point white strip there. The original reader released all five amounts on each variant. These variants test separator sensitivity. The manager of a real document may intend either a boundary or visual decoration.

## Supplied index changes

Separate interventions changed the proposed index after ordinary selection while keeping the underlying source fixed. Reversing the proposed column paths and matching cell years left the original heading word addresses unchanged. All five reassigned dates were accepted. Appending a duplicate of the first proposed cell returned four entries at h4 and three at r6. An altered numeric value and a separate unresolved-sign flag each caused refusal on both examples. These are proposal-verification probes. No natural parser behavior is inferred from those injected edits.

## Reproduction

Use the private prior-study archive with main/header and main/newheaders native runs, plus header/study/pdfs/h4.pdf and header/rep/study/pdfs/r6.pdf. Retain the earlier PyMuPDF version and pinned Fast binaries. Supply a fresh private WORK directory outside Git. This command sequence extracts the initial source through its file-addition commit and verifies its digest before executing the local study.

```bash
set -eu
umask 077
G=tools/bench/forensic_recovery11
REF=$(git log --diff-filter=A --format=%H -- "$G/bands.py" | tail -1)
git show "$REF:$G/bands.py" > "$WORK/initial.py"
echo "f720a13c4ee7824832b3389f9c423d96292ed13663f6a2f796cd180013cbe1de  $WORK/initial.py" | sha256sum -c -
ARGS=(--work "$WORK" --archive "$ARCHIVE")
python -B "$G/test_bands.py" "${ARGS[@]}" --reader "$WORK/initial.py" --prepare
bash tools/bench/forensic_witness/frozen.sh "$WORK/bands" "$WORK/bandsnative" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$G/test_bands.py" "${ARGS[@]}" --reader "$WORK/initial.py"
python -B "$G/test_bands.py" "${ARGS[@]}"
```

The last invocation tests the checkout's current implementation. The archived measurements preserve the first reader's behavior.
