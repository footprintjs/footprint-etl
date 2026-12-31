# Results

All of this was made on 30 and 31 December 2026, most of it before this repo existed. Each line of `judged.txt` names the sum of the
library that was judged, so lines of different versions cannot be mixed up:

| Library | What it was | Held-out days, played once |
|---|---|---|
| `eb6dca7e40360560` | before the transforms, under another name | 1,000,001 to 1,000,200 |
| `8e9c42a0f0f17d74` | with the transforms | 2,000,001 to 2,000,200 |
| `acda92265288791c` | the version that went public. Some sizes and lengths of time in the checks are others, and so is the time until a trouble is told, if the settings say nothing. No other calculation changed | 3,000,001 to 3,000,200 |

`mistakes.txt` belongs to the last one.

The first part of `measured.txt` was made in turns with our first try in JavaScript, which is not in this repo. The Rust half
can be measured again on a Mac:

```bash
cargo test --release -p footprint-etl --lib -- look::measure --ignored --nocapture
```
