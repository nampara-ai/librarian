# Brunel grouped headings replay

Compared Brunel 9f46974688e91df9c73b4c7a87b23127f45dc417 with its parent 2ea807bf05a6d0c0208e3a7b24ab53445be72c64 on previously collected page inputs. We reused the parent replay from the schedule review, compiled Brunel's layout module under the same settings and held extraction fixed. This is a regression test on previously inspected documents.

The 48 generated tables retained 1,328/1,776 exact amount associations. The scorer reported 448 misses, zero wrong values, 28 exact tables and zero restored or lost targets. Financial row checks stayed at 71/84, including 60/84 with period alignment. Scientific rows stayed at 43/47 and legal rows at 62/93.

One table in paper 2612.40502, page 9, element p9-e4, changed evidence from layout to ruling, changed confidence from 0.90 to 0.85 and acquired a slightly larger bounding box. The 5 by 15 table retained every cell and word index.

Official rows stayed at 79/96, including 65/96 with period alignment. Across 320 labelled row checks, the same 255 passed. The same 125 of 180 financial and official period checks passed. Across all 74 primary inputs (721 pages, 576 tables per revision), the Markdown matched exactly. The 71 model-assisted projections (93 tables) also matched in both Markdown and reconstructed document JSON. These projections include repeated source pages.

To reproduce, copy the three scripts from digit-audit/schedules to an empty scratch directory and substitute 9f46974 for af6d684. Follow schedule.md with the parent and Brunel executables in that order. For the primary and model-assisted subset, omit fontblind and fontbench from the group lists in schedule_replay.sh and diff_schedule.py. The row summary arrays list the parent followed by Brunel.
