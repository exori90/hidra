# Other families (out of scope for now)

## Legacy (K65/K70/K90/K95 legacy, M95)

`protocol = legacy` in the table (`ckb` `IS_LEGACY`): `0x1B02`, `0x1B06`,
`0x1B07`, `0x1B08`, `0x1B09`. Pre-RGB devices with a different command set.
We list them so they are recognised and **left alone**: the probe prints them
and never sends anything.

## SABRE v2/v3 PRO ultralight

`protocol = sabre-ultralight`: SABRE v2 PRO (CF / MG) and SABRE v3 PRO and
their receivers. `olh` frames them like Bragi (`0x08` target byte, 64-byte
packets) but uses a different read command (`0x04`) and a different chipset.
Treated as undocumented: recognised, battery maybe later, no writes.

## Bragi-like headsets with special receivers

VOID v2, HS80 MAX, Virtuoso MAX receivers are Bragi with `report-02/01`
framing (see [bragi.md](bragi.md#framing)). `hsc` notes that a receiver may
answer a battery GET with a paired-headset ID instead of a level, so values
outside 1–1000 are retried a few times and then reported as unavailable.

## Out of scope entirely

Cooling (Commander, iCUE LINK, Hydro/Elite AIOs, Lighting Node), PSUs, memory,
displays (Nexus, Xeneon Edge) and SCUF controllers are tagged
`out-of-scope:<kind>` in the table so the app can recognise them and never
open them. Several of these are what iCUE's CPU/temperature integration talks
to, which is exactly the class of thing this project avoids.
