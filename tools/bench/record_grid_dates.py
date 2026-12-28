"""Additional cross-format controls using the prior calendar harness unchanged."""
from collections import Counter

import record_calendar_controls as controls

LANGUAGES = {
    "english": ("29 February 2024", "28 February 2023"),
    "french": ("31 août 2024", "31 août 2023"),
    "german": ("31. März 2024", "31. März 2023"),
    "italian": ("31 maggio 2024", "31 maggio 2023"),
    "spanish": ("31 de octubre de 2024", "31 de octubre de 2023"),
    "portuguese": ("30 de junho de 2024", "30 de junho de 2023"),
}
ADDITIONAL = {
    "ambiguous_alias": ("3/4/2024", "2024-04-03"),
    "localized_alias": ("1 janvier 2024", "2024-01-01"),
    "false_leap": ("29 Feb 1900", "28 Feb 1899"),
    "real_leap": ("29 Feb 2000", "28 Feb 1999"),
    "two_orders": ("3/4/2024", "4/3/2024"),
    "dotted": ("31.12.2024", "31.12.2023"),
    "slash": ("31/08/2024", "31/08/2023"),
    "counters": ("Level 2", "Level 3"),
    "units": ("USD", "CAD"),
}
REVIEW = {"invalid_header_date", "possible_date_alias", "duplicate_header_path"}


def observe(tables, case):
    result = base(tables, case)
    result.update(Counter(s for t in tables for s in t["review"] if s in REVIEW))
    return result


if __name__ == "__main__":
    base = controls.check
    controls.CUES.update(LANGUAGES)
    controls.CUES.update(ADDITIONAL)
    controls.check = observe
    controls.main()
