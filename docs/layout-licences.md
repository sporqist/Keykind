# Licences of the bundled alternative layouts

Keykind is GPL-3.0 and ships its layouts in `layouts.json`. A layout is only bundled when its licence clearly allows it:
public domain, CC0, MIT, WTFPL or an explicit permission from the author. Everything else stays out until that's
settled (reneo-docs `layouts/SPEC.md`, "Licences"). Checked on 2026-10-15.

## Bundled

| Layout | Licence | Source |
|---|---|---|
| Colemak | public domain | [colemak.com](https://colemak.com/): "Free software released under the public domain." Tables as in Windows 11 (`KBDCMK.DLL`), including Colemak's AltGr layer. |
| Colemak-DH, Colemak-DH ISO | public domain (CC0 1.0) | [colemakmods.github.io/mod-dh](https://colemakmods.github.io/mod-dh/): "The keyboard layout and the implementations are available under the public domain." Repository [colemakmods/mod-dh](https://github.com/colemakmods/mod-dh): CC0-1.0. Tables from `klc/colemak_dh_ansi_us.klc` and `klc/colemak_dh_iso_uk.klc` (the ISO variant has UK punctuation, as in the original). |
| Dvorak | not protected | The Dvorak Simplified Keyboard was patented in 1936 (US 2,040,248, August Dvorak and William Dealey); the patent expired long ago, and a key arrangement isn't copyrightable. Tables as in Windows (`KBDDV.DLL`). |
| Graphite | MIT | [rdavison/graphite-layout](https://github.com/rdavison/graphite-layout), licence text below. Layers 1 and 2 from its README. |
| Canary | MIT | [github.com/Apsu/Canary](https://github.com/Apsu/Canary) (commit 74b0430, retrieved 2026-10-15), licence text below. Letters from the xkb file `canary`, section `basic`: the standard layout, which has the angle mod built in (ANSI: j on the Z key, q on the B key). The other keys as in US, like Graphite. |
| APTv3 | public domain (CC0 1.0) | [github.com/Apsu/APT](https://github.com/Apsu/APT) (commit f852266, retrieved 2026-10-15), `LICENSE`: CC0 1.0 Universal. Letters from the README's first table, without angle mod (the README offers it as an option). The apostrophe key types `;`, `'` sits right of `.`; shifted punctuation as in US. |
| Ergo-L | WTFPL 2 | [ergol.org](https://ergol.org/), [github.com/Nuclear-Squid/ErgoL](https://github.com/Nuclear-Squid/ErgoL) (commit 9fe0ea4, retrieved 2026-10-15), `LICENSE`: "Copyright © 2024 Léo Cazenave. This work is free. You can redistribute it and/or modify it under the terms of the Do What The Fuck You Want To Public License, Version 2, as published by Sam Hocevar." Version 1.0.0, tables from `keymaps/fr/ergol.json` (base, Shift, AltGr, AltGr+Shift). |

The "+ Neo-Ebenen" variants combine these letters with Neo's layers 3 to 6 (GPL-3.0, part of Keykind). Ergo-L has
none: its symbol layer is part of its design, and its accents come from dead keys on AltGr+Shift, which Neo's layers
would replace.
"Colemak-DH ISO + Neo-Ebenen" keeps z on the ISO key left of x, as Colemak-DH ISO has it, so Mod4 is only on right
Alt there. (It was called "Colemak-DH ISO + Neo-Ebenen (Mod4 rechts)"; a config.json with the old name still selects
it.)

Colemak's AltGr layer has a dead key on AltGr+`\` (`*` followed by c gives ©, d gives °, and so on). It has no
counterpart in the X11 compose tables Keykind uses, so that key is left empty on layer 3 instead of inventing one.

Ergo-L's dead keys on AltGr+Shift are the usual X11 ones (Kalamine's `*^` is `dead_circumflex`, `*´` `dead_acute`,
`*¸` `dead_cedilla`, `*,` `dead_belowcomma` and so on), so they go through Keykind's compose tables. The results can
differ from Ergo-L's own drivers in rare cases (e.g. some currency signs after `dead_currency`). Ergo-L's own dead key
(1DK, ★ on the key where QWERTY has o) has no X11 counterpart. It types the own keysym `own_ergol_1dk`, and
`compose/ergol.module` has its combinations, taken from the `deadkeys` section of the same `keymaps/fr/ergol.json`
(commit 9fe0ea4, WTFPL 2): à é è ê ç œ and more on the letter keys, typographic quotes on the number row, ’ on Space,
★ ★ as the dead diaeresis (ë ï ü) and ★ g as the Greek dead key. Only Ergo-L's key types that keysym, so the
sequences don't reach other layouts.

## Not bundled

| Layout | Why | Source |
|---|---|---|
| BÉPO | CC BY-SA 3.0 and GFDL 1.2; neither is compatible with GPL-3.0 (only CC BY-SA 4.0 is, one-way). "Download on request" candidate. | [bepo.fr/wiki/Licence](https://bepo.fr/wiki/Licence) |
| Hands Down | no licence statement found on [alanreiser.com/handsdown](https://sites.google.com/alanreiser.com/handsdown/home); gamification's research found CC BY-SA 3.0 US, which isn't GPL-compatible. Ask the author. | |
| Engram (Engram-en) | the current repository [binarybottle/engram](https://github.com/binarybottle/engram) has no licence file; the older Engram-2021 was MIT, but the layout changed since. Ask the author. | |
| Workman, Semimak, Sturdy, Gallium, Recurva, Focal | no licence stated (layouts/SPEC.md); author requests prepared separately | |

## Graphite licence

```
MIT License

Copyright (c) 2023 Richard Davison

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Canary licence

```
MIT License

Copyright (c) 2022 Eva Callico

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
