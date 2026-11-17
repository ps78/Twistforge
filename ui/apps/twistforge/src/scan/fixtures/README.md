# The classifier's test set

Real scans of the owner's puzzles, kept from the Scan page with **Keep for the test set** (shown
only on the development server, after a scan the engine accepted). Each scan is:

- `<puzzle>-<date>-<time>.json`: the puzzle, the colour sampled per sticker, the labels the scan
  was accepted with (the truth), and the labels the classifier gave before any correction;
- `<same name>-face<n>.jpg`: each face's photo, at most 640 pixels on its long side.

The development server writes them here (`vite.config.ts`, `/__scans`) and never over a file that
exists. `../fixtures.test.ts` classifies every scan again and expects nine in ten right with no
correction (docs/m6-plan.md, step 7). To scan with a phone, run `pnpm dev:https` in `ui/` and open
the address it prints on the phone (accepting the self-signed certificate).
