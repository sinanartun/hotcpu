// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/Chip.cs).

//! The monitoring chips on motherboards ("Super I/O").

macro_rules! chips {
    ($($chip:ident $name:literal $family:literal)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Chip {
            $($chip,)*
        }

        impl Chip {
            pub const ALL: &[Self] = &[$(Self::$chip,)*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$chip => $name,)*
                }
            }

            /// Its part of the sensors' identifiers.
            pub fn id(self) -> String {
                match self {
                    $(Self::$chip => stringify!($chip).to_ascii_lowercase(),)*
                }
            }

            /// Chips that are wired the same way share the sections in boards.txt.
            pub fn family(self) -> &'static str {
                match self {
                    $(Self::$chip => $family,)*
                }
            }
        }
    };
}

chips! {
    F71858 "Fintek F71858" "f71858"
    F71862 "Fintek F71862" "fintek"
    F71869 "Fintek F71869" "fintek"
    F71878AD "Fintek F71878AD" "other"
    F71869A "Fintek F71869A/F71811" "fintek"
    F71882 "Fintek F71882" "fintek"
    F71889AD "Fintek F71889AD" "fintek"
    F71889ED "Fintek F71889ED" "fintek"
    F71889F "Fintek F71889F" "fintek"
    F71808E "Fintek F71808E" "fintek"
    IT8613E "ITE IT8613E" "ite-b"
    IT8620E "ITE IT8620E" "ite-b"
    IT8625E "ITE IT8625E" "ite-b"
    IT8628E "ITE IT8628E" "ite-b"
    IT8631E "ITE IT8631E" "ite-b"
    IT8638E "ITE IT8638E" "ite-b"
    IT8655E "ITE IT8655E" "ite-b"
    IT8665E "ITE IT8665E" "ite-b"
    IT8686E "ITE IT8686E" "ite-b"
    IT8688E "ITE IT8688E" "ite-b"
    IT8689E "ITE IT8689E" "ite-b"
    IT8696E "ITE IT8696E" "ite-b"
    IT8705F "ITE IT8705F" "ite-a"
    IT8712F "ITE IT8712F" "ite-a"
    IT8716F "ITE IT8716F" "ite-a"
    IT8718F "ITE IT8718F" "ite-a"
    IT8720F "ITE IT8720F" "ite-a"
    IT8721F "ITE IT8721F" "ite-b"
    IT8726F "ITE IT8726F" "ite-a"
    IT8728F "ITE IT8728F" "ite-b"
    IT8771E "ITE IT8771E" "ite-b"
    IT8772E "ITE IT8772E" "ite-b"
    IT8790E "ITE IT8790E" "ite-c"
    IT8792E "ITE IT8791E/IT8792E/IT8795E" "ite-c"
    IT87952E "ITE IT87952E" "ite-c"
    NCT5585D "Nuvoton NCT5585D" "nct5585d"
    NCT610XD "Nuvoton NCT6102D/NCT6104D/NCT6106D" "nct610xd"
    NCT6771F "Nuvoton NCT6771F" "nct6771f"
    NCT6776F "Nuvoton NCT6776F" "nct6771f"
    NCT6779D "Nuvoton NCT6779D" "nct6779d"
    NCT6791D "Nuvoton NCT6791D" "nct6779d"
    NCT6792D "Nuvoton NCT6792D" "nct6779d"
    NCT6792DA "Nuvoton NCT6792D-A" "nct6779d"
    NCT6793D "Nuvoton NCT6793D" "nct6779d"
    NCT6795D "Nuvoton NCT6795D" "nct6779d"
    NCT6796D "Nuvoton NCT6796D" "nct6779d"
    NCT6796DR "Nuvoton NCT6796D-R" "nct6779d"
    NCT6796DS "Nuvoton NCT6796D-S" "nct6779d"
    NCT6797D "Nuvoton NCT6797D" "nct6779d"
    NCT6798D "Nuvoton NCT6798D" "nct6779d"
    NCT6799D "Nuvoton NCT6799D" "nct6779d"
    NCT6686D "Nuvoton NCT6686D" "nct6687d"
    NCT6687D "Nuvoton NCT6687D" "nct6687d"
    NCT6687DR "Nuvoton NCT6687D-R" "nct6687dr"
    NCT6683D "Nuvoton NCT6683D" "nct6779d"
    NCT6701D "Nuvoton NCT6701D" "nct6779d"
    W83627DHG "Winbond W83627DHG" "w83667hg"
    W83627DHGP "Winbond W83627DHG-P" "w83667hg"
    W83627EHF "Winbond W83627EHF" "w83627ehf"
    W83627HF "Winbond W83627HF" "w83627hf"
    W83627THF "Winbond W83627THF" "w83627thf"
    W83667HG "Winbond W83667HG" "w83667hg"
    W83667HGB "Winbond W83667HG-B" "w83667hg"
    W83687THF "Winbond W83687THF" "w83627thf"
}
