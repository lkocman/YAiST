# Printers and scanners

Printers and scanners came up in 136 topics over the past two years. Most are HP and Epson devices, and the move to Leap 16 (no YaST printer module).

## Can I install Epson's Linux RPM drivers for my printer (Epson L3210)?

Epson now offers RPM downloads (ESC/P driver, Epson Scan2, printer utility). The answer: don't use them as they are, because the repository and the downloaded RPMs are not signed and openSUSE has no key to check them. The thread suggests no replacement; a driverless (IPP) setup is the safe thing to try first. Leap 16, April 2026; this thread has by far the most views of the theme.

In YAiST: helps: "Printers → Add printer" (driverless IPP Everywhere) and "Printers → Find printers".

Threads: [Drivers for Epson L3210](https://forums.opensuse.org/t/193096)

Confidence: medium (accepted, answered by a moderator, asker confirmed, Leap 16; it is a warning, not a full setup); reviewed: no

## simple-scan can't download the HP scanner plugin

After a Tumbleweed update the HP plugin for the scanner could not be downloaded, and installing a downloaded copy failed because of the missing `.asc` signature file. What worked: put the plugin file (`hplip-3.26.4-plugin.run`) in a directory and run

```sh
hp-plugin -i -p .
```

in it, with HP's matching `.asc` signature file next to it, so hp-plugin can check that the installer really comes from HP. The thread's poster got a complaint about the `.asc` file and skipped the check; don't: the plugin runs as root, and the signature is what tells you the file wasn't tampered with. If the check fails, download both files again from HP. Tumbleweed, May 2026.

In YAiST: helps: "Printers → Install HP drivers" (hplip and hplip-sane). The plugin step is not yet.

Threads: [Cannot download HP scanner plugin](https://forums.opensuse.org/t/194132)

Confidence: medium (accepted, answered by a moderator, asker confirmed, Tumbleweed 2026; lowered because the thread skipped the signature check, which this page doesn't repeat); reviewed: no

## Printing stops with "Filter failed" (HP DeskJet) after an update

`lpstat -l -o` showed `Status: Filter failed` and `job-completed-with-errors` for both PDF and text jobs. The printer's queue used an old PPD. The answer: choose the PPD version that matches the installed HPLIP (3.26.4) and uses the `hpcups` driver. Delete the queue and add the printer again with that driver. Leap 16.0, June 2026.

In YAiST: fixes: "Printers → Remove", then "Printers → Add HP printer" (hp-setup) with HPLIP.

Threads: [Printing stops with "Filter failed"](https://forums.opensuse.org/t/194360)

Confidence: high (accepted, answered by a moderator, regular-plus member, asker confirmed, Leap 16 in 2026); reviewed: no

## Network printer on Leap 16 (alpha): test page fails with "No such file or directory" and "Unsupported document-format text/plain"

There is no YaST printer module in Leap 16, and KDE's printer settings showed the printer but printing failed. A moderator asked whether the `cups-filters` package was missing; the asker came back and confirmed. The missing package was the suggested cause (`sudo zypper in cups-filters`). The thread is from the 16 alpha, so check whether it is still needed.

In YAiST: helps: "Printers → Add printer" (driverless IPP) and "Printers → Test page".

Threads: [Setting up a printer in KDE on Leap 16 Alpha](https://forums.opensuse.org/t/184485)

Confidence: medium (accepted, answerer a leader, asker confirmed; the answer is a question and written for the alpha); reviewed: no

## Where do I add a printer on Leap 16 now that YaST is gone (Kyocera and others)?

Cockpit is a web page, not a menu entry: open http://localhost:9090/ in a browser (only reachable from your own computer by default), or install `cockpit-client-launcher` for a window of its own. For printers, CUPS's own web page at http://localhost:631/admin ("Add Printer", with the root password) or the desktop's printer settings do the job once the vendor's driver package is installed. Many current printers work driverless (IPP Everywhere) without any vendor driver.

In YAiST: "Printers → Find printers" lists the printers on the network and USB, "Printers → Add printer" sets one up, "Printers → Test page" checks it.

Threads: [Help setting up a Kyocera printer on Leap 16](https://forums.opensuse.org/t/197582)

Confidence: medium (not accepted; answers with 2 likes each, one from a moderator; Leap 16, December 2026); reviewed: no
