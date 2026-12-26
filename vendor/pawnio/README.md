# PawnIO runtime

SmbusPIIX4.bin, LpcIO.bin and AMDFamily17.bin are the unmodified signed official modules from PawnIO.Modules 0.2.12.
Source and release are available at https://github.com/namazso/PawnIO.Modules/tree/0.2.12 and https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12 .
The module is LGPL-2.1-or-later. COPYING is included.

PawnIOLib.dll is the unmodified x64 communication library installed by the official PawnIO 2.2.0 installer, https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0 .
The upstream library sources and header are included here and available at https://github.com/namazso/PawnIO/tree/master/PawnIOLib .
This library is LGPL-2.1-or-later and is loaded dynamically. It may be replaced with an ABI-compatible build.
The DLL is copied next to the executable during compilation.

The kernel driver is a separate system installation from https://pawnio.eu/ .
FreeRGB does not load unsigned modules or disable signature checking.

LpcIO is used only for identified B450 AORUS M / IT8686E temperature and fan registers.
AMDFamily17 is used only to read the AMD temperature SMN register. No voltage,
clock, power-limit or firmware commands are exposed by FreeRGB.
