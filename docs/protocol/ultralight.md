# SABRE V2 PRO family

From `olh` only; not tried on a real mouse. For the SABRE V2 PRO, MG and CF, by cable
and through their receivers (`0x2B2A`, `0x2B34`, `0x2B35`). The SABRE V3 PRO is not one
of them: it speaks Bragi after some kind of login, and the app leaves it alone.

- Report `0x08` both ways, 17 bytes with its number. All bytes together make `0x55`;
  the last one is the checksum that sees to that.
- `08 03 ... 4A` asks a receiver whether the mouse is there; byte 6 of the answer
  is 1 or 0.
- `08 04 ... 49` asks for the battery; byte 6 is percent. Whether it is charging is not
  known, so the app shows it as not charging.
- `08 07` writes settings (DPI, buttons, sleep). It seems to change what the mouse
  stores, and nobody has described how to read the old values first. The app has no
  code for it.
