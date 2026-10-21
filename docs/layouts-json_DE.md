# Layouts anpassen

[English](layouts-json.md) · [Zurück zur README](../README_DE.md)

In `layouts.json` kannst du Layouts anpassen und hinzufügen. Jeder Eintrag hat folgende Parameter:

- `"name"`: Name des Layouts, wie er im Menü erscheint.
- `"dllName"` (optional): Name der zugehörigen Treiber-DLL, falls es eine gibt.
- `"modifiers"`: Scancodes aller Modifier, auch der normalen Windows-Modifier. Mit `+` am Ende wird das Extended-Bit gesetzt, zum Beispiel `36+` für die rechte Shift-Taste. Mögliche Modifier sind `LShift`, `LCtrl`, `LAlt`, `LMod3`, `LMod4` (jeweils auch rechts) sowie `Mod5` bis `Mod9`.
- `"layers"`: Modifier-Kombinationen für jede Ebene. Die Ebenen werden nacheinander geprüft, die erste passende gilt.
- `"capslockableKeys"`: Scancodes, die von Capslock beeinflusst werden, typischerweise alle Buchstaben inklusive „äöüß“.
- `"map"`: das eigentliche Layout, ein Array pro Scancode mit einem Eintrag pro Ebene:
    - `"keysym"`: X11-Keysym der Taste, aus `keysymdef.h` oder in der Form `U1234` für Unicode-Zeichen. Wird für Compose gebraucht.
    - **Entweder** `"vk"`: Windows Virtual Key, nur für Steuertasten.
    - **Oder** `"char"`: das Zeichen, das die Taste erzeugt.
    - `"label"` (optional): Beschriftung für die Bildschirmtastatur, sonst gilt `"char"`.
    - `"mods"` (optional, nur bei `"vk"`): Modifier, die gedrückt (`true`) oder losgelassen (`false`) werden sollen. Beispiel: `"mods": {"LCtrl": true, "LAlt": true}`. Möglich sind `LShift`, `RShift`, `LCtrl`, `RCtrl`, `LAlt`.

Bewährter Ablauf für ein neues Layout:

1. Bestehendes Layout kopieren und umbenennen.
2. Die Zeilen der Buchstabentasten (ab Scancode `0C`) so ordnen, dass sie von oben links nach unten rechts in der Reihenfolge der Tastatur stehen.
3. Mit Blockauswahl die Scancodes eines bestehenden Layouts kopieren und die (jetzt falsch geordneten) Scancodes des neuen Layouts überschreiben.
4. Mit Blockauswahl Ebenen 3 und 4 eines bestehenden Layouts kopieren und Ebenen 3 und 4 des neuen Layouts überschreiben.
5. `modifiers` und `capslockableKeys` bei Bedarf anpassen.

So bleiben Ebenen 3 und 4 an ihrer Stelle, und die anderen Ebenen folgen der neuen Buchstabenanordnung.

Diese Regex hilft beim Ausrichten der Spalten: `"[\dA-Fa-f]+\+?": *\[(\{.*?\}, *){5}\{`
