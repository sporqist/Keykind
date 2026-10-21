# Customizing layouts

[Deutsch](layouts-json_DE.md) · [Back to the README](../README.md)

Layouts can be changed and added in `layouts.json`. Each entry has these parameters:

- `"name"`: the layout's name as shown in the menu.
- `"dllName"` (optional): name of the matching driver DLL, if there is one.
- `"modifiers"`: scancodes of all modifiers, including the normal Windows modifiers. A `+` at the end sets the extended bit, e.g. `36+` for right Shift. Possible modifiers are `LShift`, `LCtrl`, `LAlt`, `LMod3`, `LMod4` (each also on the right) and `Mod5` to `Mod9`.
- `"layers"`: the modifier combination of each layer. Layers are checked in order; the first one that matches applies.
- `"capslockableKeys"`: scancodes affected by Capslock, usually all letters including "äöüß".
- `"map"`: the layout itself, an array per scancode with one entry per layer:
    - `"keysym"`: the key's X11 keysym, from `keysymdef.h` or as `U1234` for Unicode characters. Used for compose.
    - **Either** `"vk"`: a Windows virtual key, only for navigation and control keys.
    - **Or** `"char"`: the character the key types.
    - `"label"` (optional): label on the on-screen keyboard, otherwise `"char"` is shown.
    - `"mods"` (optional, only with `"vk"`): modifiers to press (`true`) or release (`false`). Example: `"mods": {"LCtrl": true, "LAlt": true}`. Possible are `LShift`, `RShift`, `LCtrl`, `RCtrl`, `LAlt`.

A workflow that works well for a new layout:

1. Copy an existing layout and rename it.
2. Reorder the lines of the letter keys (from scancode `0C`) so they read from top left to bottom right in keyboard order.
3. With block selection, copy the scancodes of an existing layout over the (now misordered) scancodes of the new one.
4. With block selection, copy layers 3 and 4 of an existing layout over layers 3 and 4 of the new one.
5. Adjust `modifiers` and `capslockableKeys` if needed.

This keeps layers 3 and 4 in place while the other layers follow the new letter arrangement.

This regex helps align the columns: `"[\dA-Fa-f]+\+?": *\[(\{.*?\}, *){5}\{`
