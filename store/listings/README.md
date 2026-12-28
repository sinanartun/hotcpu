# Store listing texts in other languages

`store-listings.json` holds the Microsoft Store listing for each of the 28 app languages besides English. Each entry has a title, description, "What's new" text and 10 product features. The keys are Partner Center listing codes, such as `pt-br` and `zh-hans`.

Run `python -B store/listings/source/build.py` from the repository root to regenerate the JSON. The descriptions come from `tx1.py` through `tx4.py`, the error reporting text from `er115.py` and the release notes from `rn1161.py`. Keep the English and Turkish notes in `store/STORE_SUBMISSION.md` in sync. The script checks language coverage and text limits before writing the file.

For Bengali, Hindi, Marathi, Punjabi, Tamil and Telugu, the description and "What's new" say that the benchmark window stays in English in that language.

The translations were generated with AI. No native speaker has checked them.

The listings were imported into Partner Center with the same 7 screenshots as the English listing (`store/screenshots-1.0.12`).
