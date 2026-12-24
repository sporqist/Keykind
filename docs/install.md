# Installing Keykind

[Deutsch](install_DE.md) · [Back to the README](../README.md)

`Keykind-Setup-<version>.msi` is for PCs with an Intel or AMD processor, `Keykind-Setup-<version>-arm64.msi` for PCs with an ARM processor. Windows 10 version 1809 or newer.

## For the whole PC or only for you

- **For all accounts on this PC** (needs an administrator): Keykind goes to `C:\Program Files\Keykind` and starts at sign-in with the highest rights the account has, so it also works in programs that run as administrator. Every account can switch it on or off for itself in the settings, "Start Keykind when I sign in". With "Other accounts start without Keykind" it is off for the others until they switch it on.
- **Only for me** (no administrator needed): Keykind goes to `%LOCALAPPDATA%\Programs\Keykind`. It doesn't work in programs that run as administrator, and only an administrator can install the Windows layout drivers.

Settings are always in `%APPDATA%\Keykind`, for each account. Neither updating nor uninstalling touches them.

## Uninstalling

Under Windows' installed apps. This also removes the Neo drivers Keykind installed. To keep them, choose "Modify" there (or open the MSI again) and clear the checkbox before removing.

## Without questions, for administrators

```
msiexec /i Keykind-Setup-v1.0.0.msi /qn KEYKIND_FAMILY=Bone KEYKIND_UPDATES=off
```

| Property | Values | Without it |
|---|---|---|
| `KEYKIND_FAMILY` | `Neo`, `NeoQwertz`, `Bone`, `3l`, `Noted` | `Neo` |
| `KEYKIND_AUTOSTART` | `1`, `0`: no start at sign-in, for nobody | `1` |
| `KEYKIND_NEW_ACCOUNTS` | `on`, `off`: whether Keykind starts for accounts that haven't chosen themselves | `on` |
| `KEYKIND_ONLY_ME` | `1`: on for the account that installs, off for the others. Ignored if the system account installs. | `0` |
| `KEYKIND_UPDATES` | `install` (at the next start), `notify` (only tell), `off`. Holds for every account; the settings show it as set by the administrator. | each account chooses |
| `KEYKIND_START` | `0`: don't start Keykind after installing | `1` |
| `MSIINSTALLPERUSER` | `1`: only for the account that installs | for the whole PC |
| `KEEP_DRIVERS` | `1`, when uninstalling: leave the Neo drivers installed | they are removed |

Updates keep what was chosen before. If your deployment tool looks after versions itself, set `KEYKIND_UPDATES=off`, or Keykind updates itself.

The settings window needs the Windows App Runtime 2.4. Without it Keykind works, and the settings open as `config.json` in an editor. The installer doesn't bring it along; [get it from Microsoft](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads).
