"""Run the earlier standard OCR choice alongside all structure models.

Use the dp_pair CLI and pass --modes all. The same corpus and metrics
are used for all profiles. Keep the exact dp_pair.py hash with the results.
"""
import dp_pair

if __name__ == "__main__":
    dp_pair.MODES["all"] = ["--ocr=standard", "--structure=all"]
    dp_pair.main()
