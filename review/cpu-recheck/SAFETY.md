# Safety amendment, December 27

An independent code review of c64a876 preceded any ParseBench scores in this recheck. It identified two counterexamples. A heading followed by dotted leaders and two numeric columns could lose the section split. A currency symbol followed by digits across a narrow gutter could defeat the existing check for adjacent fields. Preserve the earlier section rule and limit the spacing exception to recognized decimal or grouping punctuation. Keep any accuracy costs in the record. Both changes use synthetic examples.

The first Standard runs on c64a876 were in flight. Retain and score them. Move the queued Selective runs to the guarded executable and run Standard again on that same executable. Freeze with no further production changes. Use the guarded build for both DP-Bench profiles, both ParseBench profiles, the release checks and external confirmation. No permission to change parser logic based on these public scores.
