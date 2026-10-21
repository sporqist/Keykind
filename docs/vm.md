# Virtual machines and remote desktop

[Deutsch](vm_DE.md) · [Back to the README](../README.md)

As soon as operating systems run "inside" each other, alternative layouts almost always get tricky. VM programs and remote desktop clients behave differently, so there is no universal solution, only a basic rule and a few tested setups.

Basic rule: the *innermost* system handles the alternative layout, all outer systems run QWERTZ. For VMs that means QWERTZ on the host and the matching Neo driver in the guest; for remote desktop, QWERTZ locally and a Neo driver on the remote system.

If a program works better without Keykind, put it on the blacklist; Keykind then switches off there automatically.

## WSL with VcXsrv as X server

Use QWERTZ in Windows (without Keykind), then set the Neo layout in X11. For Neo the command is `setxkbmap de neo`; other layouts may need a matching xkbmap installed first.

## VirtualBox

Use QWERTZ on the host, then install a Neo driver (e.g. Keykind) in the guest.

## [Remote Desktop Manager](https://remotedesktopmanager.com/)

Here Keykind in standalone mode on the local system with QWERTZ on the remote system seems to work. At least letters and (non-Unicode) special characters arrive correctly.
