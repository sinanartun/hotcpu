# Store listing texts in other languages

`store-listings.json` holds the Microsoft Store listing for each of the 28 app languages besides English. Each entry has a title, description, "What's new" text and 10 product features. The keys are Partner Center listing codes, such as `pt-br` and `zh-hans`.

The texts are written in `source/tx1.py` to `source/tx4.py`. To regenerate the JSON, run `python source/build.py` from the `source` folder, then move the output here. The build checks the limits: 1,500 characters for "What's new" and 200 for each feature.

For Bengali, Hindi, Marathi, Punjabi, Tamil and Telugu, the description and "What's new" say that the benchmark window stays in English in that language.

The translations were written by Claude. No native speaker has checked them.

The listings were imported into Partner Center with the same 7 screenshots as the English listing (`store/screenshots-1.0.12`).
