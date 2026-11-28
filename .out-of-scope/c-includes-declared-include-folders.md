# c-includes: include folders declared in the map

A map can't name the include folders that the `c-includes` extractor tries before its path-ending match, the way a compiler tries its `-I` folders in order. The extractor needs no config: it reads no `CMakeLists.txt`, Makefile or `compile_commands.json` and runs no build tool (`docs/adr/0002-extractors-read-text-only.md`). Its rules are in `docs/studio/behaviour/map.md` under `c-includes`, from spec #806.

## Why this is out of scope

#748's grilling (Q12) chose to ship the extractor without this setting, for three reasons.

**It doesn't change a map yet.** The research (`docs/studio/research/c-cpp-extractor.md`, round 4 item 4 and round 4b) compared the extractor against each build's own `-I` folders. With the settled rules (next to the file, the system-header list, the path-ending match, test files skipped, ignored copies blocking, and the folder tie-break), bitcoin `afedb19cca4c` keeps 128 Unsure includes. On a proxy map none of them costs a part-to-part link, because an Unsure include only relaxes the including file's links to its candidates' parts. Declaring `src` would make bitcoin's lines perfect (5089 right, 0 wrong, 0 Unsure), but nobody would see the difference on the map.

**A map-format key is costly to get wrong.** `Map` rejects unknown keys, so a map that uses a new key fails on any older plotkeeper. The shape is also undecided: a top-level key, or a per-extractor setting under `extractors`. The repositories that would show the right shape, monorepos especially, haven't been tried. Picking it from bitcoin and redis alone risks freezing the wrong format.

**A declared order can draw wrong lines.** For redis `15d19442c4cd`, declaring `src` before `deps/hiredis` gives 3 wrong lines (`<sds.h>`), while the build's own order gives 0. Today those includes stay Unsure, which costs a little precision. A declared list would add a new way to be wrong, and it would need a check that catches a bad order.

## When to reconsider

Open a fresh issue when a real map shows either of these:

- an Unsure include costs a part-to-part link, so the link shows as unproven or is missing from the map;
- `check`'s Unsure notes are too noisy to read.

That issue needs a grilling on three questions:

- where the setting lives (a top-level key or under `extractors`), and what an older plotkeeper does with it;
- whether First map's drafter proposes the folders from `CMakeLists.txt` and Makefiles for Daniel to review;
- how a wrong order gets caught, for example a note when a declared folder shadows a candidate that unique matches put elsewhere.

A declared folder is tried before ignored copies, so the blocking rule in `docs/adr/0004-c-includes-an-ignored-copy-keeps-an-include-unsure.md` doesn't get in its way.

## Prior requests

- #801: "Studio map: c-includes, include folders declared in the map (parked until a real map needs them)"
