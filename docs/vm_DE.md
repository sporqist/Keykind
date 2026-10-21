# Virtuelle Maschinen und Remote Desktop

[English](vm.md) · [Zurück zur README](../README_DE.md)

Sobald mehrere Betriebssysteme „ineinander“ laufen, wird es mit alternativen Layouts fast immer haarig. VM-Programme und Remote-Desktop-Clients verhalten sich unterschiedlich, deshalb gibt es keine universelle Lösung, sondern eine Grundregel und ein paar erprobte Einstellungen.

Grundregel: Das *innerste* System übernimmt das Alternativlayout, alle äußeren Systeme laufen mit QWERTZ. Bei VMs heißt das QWERTZ im Wirt und den passenden Neo-Treiber im Gast, bei Remote Desktop QWERTZ lokal und einen Neo-Treiber im entfernten System.

Funktioniert ein Programm ohne Keykind besser, gehört es auf die Ausschlussliste; dann schaltet sich Keykind dort automatisch aus.

## WSL mit VcXsrv als X-Server

In Windows QWERTZ (ohne Keykind), dann das Neo-Layout in X11 einstellen. Für Neo lautet der Befehl `setxkbmap de neo`, für andere Layouts muss eventuell noch eine passende xkbmap installiert werden.

## VirtualBox

Im Wirtssystem QWERTZ einstellen, dann einen Neo-Treiber (z. B. Keykind) im Gastsystem installieren.

## [Remote Desktop Manager](https://remotedesktopmanager.com/)

Hier geht offenbar auch Keykind im Standalone-Modus auf dem lokalen System mit QWERTZ auf dem entfernten System. Zumindest Buchstaben und (Nicht-Unicode-)Sonderzeichen kommen dann richtig an.
