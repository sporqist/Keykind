# Keykind installieren

[English](install.md) · [Zurück zum README](../README_DE.md)

`Keykind-Setup-<Version>.msi` ist für PCs mit Intel- oder AMD-Prozessor, `Keykind-Setup-<Version>-arm64.msi` für PCs mit ARM-Prozessor. Ab Windows 10 Version 1809.

## Für den ganzen PC oder nur für dich

- **Für alle Konten auf diesem PC** (braucht Administratorrechte): Keykind kommt nach `C:\Program Files\Keykind` und startet beim Anmelden mit den höchsten Rechten, die das Konto hat. So funktioniert es auch in Programmen, die als Administrator laufen. Jedes Konto kann es in den Einstellungen für sich ein- oder ausschalten: „Keykind beim Anmelden starten“. Mit „Andere Konten starten ohne Keykind“ ist es für die anderen aus, bis sie es einschalten.
- **Nur für mich** (ohne Administratorrechte): Keykind kommt nach `%LOCALAPPDATA%\Programs\Keykind`. In Programmen, die als Administrator laufen, funktioniert es dann nicht, und die Windows-Treiber der Layouts kann nur ein Administrator installieren.

Die Einstellungen liegen immer in `%APPDATA%\Keykind`, für jedes Konto eigene. Weder Updates noch das Deinstallieren ändern daran etwas.

## Deinstallieren

In Windows unter den installierten Apps. Dabei verschwinden auch die Neo-Treiber, die Keykind installiert hat. Wenn du sie behalten willst, wähle dort „Ändern“ (oder öffne die MSI-Datei noch einmal) und nimm vor dem Entfernen das Häkchen heraus.

## Ohne Rückfragen, für Administratoren

```
msiexec /i Keykind-Setup-v1.0.0.msi /qn KEYKIND_FAMILY=Bone KEYKIND_UPDATES=off
```

| Eigenschaft | Werte | Ohne Angabe |
|---|---|---|
| `KEYKIND_FAMILY` | `Neo`, `NeoQwertz`, `Bone`, `3l`, `Noted` | `Neo` |
| `KEYKIND_AUTOSTART` | `1`, `0`: startet bei niemandem beim Anmelden | `1` |
| `KEYKIND_NEW_ACCOUNTS` | `on`, `off`: ob Keykind bei Konten startet, die noch nichts gewählt haben | `on` |
| `KEYKIND_ONLY_ME` | `1`: an für das installierende Konto, aus für die anderen. Wird übergangen, wenn das Systemkonto installiert. | `0` |
| `KEYKIND_UPDATES` | `install` (beim nächsten Start), `notify` (nur Bescheid sagen), `off`. Gilt für alle Konten; die Einstellungen zeigen es als von der Administration festgelegt. | jedes Konto wählt selbst |
| `KEYKIND_START` | `0`: Keykind nach der Installation nicht starten | `1` |
| `MSIINSTALLPERUSER` | `1`: nur für das installierende Konto | für den ganzen PC |
| `KEEP_DRIVERS` | `1`, beim Deinstallieren: die Neo-Treiber installiert lassen | sie werden entfernt |

Updates behalten, was vorher gewählt war. Wenn euer Verteilungswerkzeug selbst auf Versionen achtet, setzt `KEYKIND_UPDATES=off`, sonst aktualisiert sich Keykind selbst.

Das Einstellungsfenster braucht die Windows App Runtime 2.4. Keykind funktioniert auch ohne; die Einstellungen öffnen sich dann als `config.json` im Editor. Der Installer bringt sie nicht mit; [bei Microsoft gibt es sie](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads).
