# FB-03 reproduction

Run from the repository root. The committed receipts support a standard-library audit. The audit checks internal consistency, code pins, prior grade matches, registrations, recorded refusals and aggregate arithmetic. It cannot re-extract the private inputs or confirm every pixel.

```sh
python -I -S tools/bench/forensic_recovery11/check.py
```

## Preparing the studies

Use the [native dependencies and historical protocols](../receipts/README.md), Python 3.12, blake3, PyMuPDF 1.26.6 and Poppler. The PDF cell checks require the optional PDF reader. Keep work outside Git. Pass the pinned Fast parser, PDFium library and records executable as PARSER, PDFIUM and RECORDS. Use an empty private OUT folder. Keep the native layout files, hashes and reports from each run together. A fresh run can have different layout IDs from path or timing changes. Compare the actual counts and retained evidence. Tests that compare prior index identities require the original cached layouts and projections.

Use each study protocol to obtain the publisher PDFs and verify the derived documents and keys. The URLs, SHA-256 manifests and tools are in [filing11](../../../tools/bench/instance_filing11/PROTOCOL.md), [second11](../../../tools/bench/instance_second11/PROTOCOL.md), [notes11](../../../tools/bench/instance_notes11/PROTOCOL.md), [notesrep11](../../../tools/bench/instance_notesrep11/PROTOCOL.md) and [noteslast11](../../../tools/bench/instance_noteslast11/PROTOCOL.md). The frozen source versions matter if a publisher replaces an annual report. Reproduce each source preparation in its own empty directory. Source screening, negative page creation, overlap checks and answer transcription remain independent of reader selection. The earlier studies have their own separate native runs.

## Current reader

Use Bash. In the following examples FILES and SECOND are the prepared roots for filing11 and second11. Put SECOND in a subdirectory called study and the prepared controls in the sibling negative directory. Place each bank study at BANKS/study-name. Use fresh destinations. A frozen.sh command is needed once per input set.

```bash
set -eu
umask 077
B=tools/bench
H=$B/forensic_recovery11
Z=$B/forensic_witness/frozen.sh
for name in filing11 second11; do
  work=$FILES
  if [[ "$name" == second11 ]]; then work=$SECOND; fi
  native="$OUT/$name"
  bash "$Z" "$work" "$native" "$PARSER" "$PDFIUM" "$RECORDS"
  python -B "$H/trial11.py" "$name" "$work" "$native" --export "$native/indices" > "$native/grade.json"
  python -B "$B/instance_$name/lookup.py" --root "$work" --layouts "$native/layouts" --indices "$native/indices" > "$native/lookup.json"
  python -B "$H/deletions.py" "$name=$native" > "$native/deletions.json"
done
bash "$Z" "$SECOND/../negative" "$OUT/negative" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$H/blank.py" "$SECOND/.." "$OUT/second11" "$OUT/negative" "$OUT/second11/indices"
python -B "$H/context_trial.py" "$SECOND" "$OUT/pair" --prepare
bash "$Z" "$OUT/pair" "$OUT/pair-run" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$H/context_trial.py" "$SECOND" "$OUT/pair" --single "$OUT/second11" --paired "$OUT/pair-run"
python -B "$H/exchange_trial.py" "second11=$SECOND=$OUT/second11=$OUT/second11/indices"
```

The exchange trial additionally accepts receipts10, receiptconfirm and receiptlast in the same name=work=native=indices format. The 14 historical panel scripts use the same trial11.py interface. For next-old pass fresh, pages, parallel, replication, finalpages and finalfresh as individual name=native arguments to deletions.py. For next-replay pass receipts10, receiptconfirm and receiptlast. Use whole11.py with the prepared receipts10 root and original complete FB-02 filing run for a hash-locked comparison. See the separate [continuation study](wrap.md), [heading trial](heading.md), [PDF controls](bands-audit.md) and [scope study](scope.md).

## Paired reporting entities

```bash
args=()
for entry in notes:notes11 rep:notesrep11 last:noteslast11; do
  tag=${entry%:*}
  study=${entry#*:}
  work="$BANKS/$study"
  native="$OUT/$study"
  bash "$Z" "$work" "$native" "$PARSER" "$PDFIUM" "$RECORDS"
  for mode in first expanded; do
    python -B "$H/owner_trial.py" "$study" "$work" "$native" "$mode" > "$OUT/$tag-$mode.json"
  done
  python -B "$H/cross_trial.py" "$study" "$work" "$native" "$OUT/$tag-expanded.json" > "$OUT/$tag-revisit.json"
  args+=("$tag=$work=$native")
done
python -B "$H/review_trial.py" --receipts "$OUT" "${args[@]}"
```

For the API set PYTHONPATH to tools/bench and import forensic_recovery11.review. Pass Path instances for the PDF, native layout and native records JSON. Supply the expected BLAKE3 source and layout digests and canonical ledger.digest of the projection from an independently trusted run. The callable requests a label, full printed issuer, explicit role (parent or consolidated), scale such as thousands, and the original row address. A PDF or index chosen by an untrusted caller cannot vouch for itself. The interface emits an independent copy of evidence and keeps review candidates out of the qualified value field.

The aggregate trials are independent engineering checks. They share some layouts, account concepts and earlier code. They should not be combined as independent training or test observations.

## Decision history

[First recovery policy](https://github.com/nampara-ai/librarian/commit/8a1c978a88f8804aba3a7e310e1ded8e761930ef) · [Annual orphan detector](https://github.com/nampara-ai/librarian/commit/b420d242717ebf9a9b1075dff9257c4effb29e1b) · [Initial paired scope reader](https://github.com/nampara-ai/librarian/commit/e52376cf22cce693ca55ec5cd759b7590cc61d71) · [Revised scope reader](https://github.com/nampara-ai/librarian/commit/b5ac9856f86889bd1f5eea1bd8db932d10cd3f74) · [Two-identity verifier frozen before the final pair study](https://github.com/nampara-ai/librarian/commit/c87b34bf648e54b5b9c828d0f22dd8c4dbe3ec18)

The SHA links identify GitHub equivalents of the local experiment commits. Their trees and first-parent order match the local snapshots. These checkpoints record the development sequence. They are not a third-party preregistration.
