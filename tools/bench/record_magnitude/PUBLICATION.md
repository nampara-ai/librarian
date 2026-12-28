The original preregistration digest of ORIGINAL_LOCK.sha256 is b0f1c3c29edf6cc54cefea1cc4b00e0397bce3c2019dcb12708ebdac54f8e132. The publication copy adds a Ruff security annotation to each of three pinned command calls and removes one blank line between imports. The original and annotated Python syntax trees were checked for equality. The scoring rules, inputs, all executable statements, outputs and digests in the registry retain their original values. Verify the original evaluation script digest by removing those comments and restoring the line in memory.

    sed 's/  # noqa: S603 - executable and script digests checked above$//' magnitude_eval.py | sed '/^from blake3 import blake3$/G' | sha256sum

LOCK.sha256 lists the files as distributed, including the results and original preregistration.
