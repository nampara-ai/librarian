"""Exhaust the records calendar helper window against Python's Gregorian reference."""

from datetime import date

for year in range(1800, 2200):
    for month in range(1, 13):
        for day in range(33):
            label = f"{year:04}-{month:02}-{day:02}"
            try:
                today = date(year, month, day)
            except ValueError:
                print(0, label, "2000-01-01", sep="\t")
                continue
            other = today.replace(day=1 if day != 1 else 2)
            print(1, label, other.isoformat(), sep="\t")
            print(0, label, f"{day}/{month}/{year}", sep="\t")
            print(0, label, f"{month}/{day}/{year}", sep="\t")
