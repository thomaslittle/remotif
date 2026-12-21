//! Source-backed setup copy. `verified` means the whole brand's network setup
//! is verified, not merely that Google's generic developer menu is documented.
//! Coverage and gaps: docs/setup-sources.md, checked 2026-10-18.

pub struct BrandGuide {
    pub label: &'static str,
    pub verified: bool,
    pub pairing_note: &'static str,
    pub source: &'static str,
    pub checked_on: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionIssue {
    Refused,
    Unauthorized,
    Timeout,
    Other,
}

const GOOGLE_BUILD: &str = "https://developers.google.com/cast/docs/registration";
const PAIRING: &str = "If your TV offers Wireless debugging, use Pair using pairing code. Enter that screen's address and code for pairing. To connect afterward, use the address on the main Wireless debugging screen; its port can differ. This menu is not confirmed for your model.";
const ALLOW: &str =
    "When Allow USB debugging? appears, select Always allow from this computer, then confirm.";

const GUIDES: [BrandGuide; 6] = [
    BrandGuide {
        label: "Sony Bravia Google TV",
        verified: false,
        pairing_note: "The tested Bravia's working connection does not establish a Wireless debugging menu. Do not assume USB debugging alone enables Wi-Fi. Other Sony models may differ.",
        source: GOOGLE_BUILD,
        checked_on: "2026-10-18",
    },
    BrandGuide {
        label: "Google TV Streamer",
        verified: false,
        pairing_note: PAIRING,
        source: "https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi",
        checked_on: "2026-10-18",
    },
    BrandGuide {
        label: "Chromecast with Google TV",
        verified: false,
        pairing_note: PAIRING,
        source: "https://developers.google.com/cast/codelabs/cast-videos-android",
        checked_on: "2026-10-18",
    },
    BrandGuide {
        label: "TCL Google TV",
        verified: false,
        pairing_note: PAIRING,
        source: "https://support.tcl.com/en_US/us-googletv-common-questions/tcl-google-tv-walkthrough-settings",
        checked_on: "2026-10-18",
    },
    BrandGuide {
        label: "Hisense Google TV",
        verified: false,
        pairing_note: PAIRING,
        source: "https://files.hisense-usa.com/download/f256706c996c667f",
        checked_on: "2026-10-18",
    },
    BrandGuide {
        label: "onn. Google TV",
        verified: false,
        pairing_note: PAIRING,
        source: GOOGLE_BUILD,
        checked_on: "2026-10-18",
    },
];

/// Matches the six brand tiles. An unknown index safely falls back to Sony.
pub fn guide(index: usize) -> &'static BrandGuide {
    GUIDES.get(index).unwrap_or(&GUIDES[0])
}

/// These are likely causes, not a diagnosis from an error string alone.
pub fn connection_hint(index: usize, issue: ConnectionIssue) -> &'static str {
    match issue {
        ConnectionIssue::Unauthorized => ALLOW,
        ConnectionIssue::Timeout => {
            "The TV did not answer. Check both devices are on the same Wi-Fi and recheck the TV's current connection address. Guest networks can block connections."
        }
        ConnectionIssue::Refused => match index {
            0 => {
                "The Bravia refused the connection. Its debugging switch may be off, or the port may be wrong. The exact switch is still unconfirmed; USB debugging alone is not verified."
            }
            1 => {
                "The Streamer refused the connection. Debugging may be off, or the port may be wrong. If Wireless debugging exists, use its connection address, not its pairing address. Model steps remain unverified."
            }
            2 => {
                "Chromecast refused the connection. Debugging may be off, or the port may have changed. Google's older connection guide does not confirm the current switch; check the TV's connection address."
            }
            3 => {
                "TCL refused the connection. Debugging may be off, or the port may be wrong. Check your model's User Manual or User Guide; its network switch remains unverified."
            }
            4 => {
                "Hisense refused the connection. Debugging may be off, or the port may be wrong. Check your model's manual; the official guide found does not verify its network switch."
            }
            _ => {
                "onn. refused the connection. Debugging may be off, or the port may be wrong. Official model steps are unverified. If Wireless debugging exists, use its connection address after pairing."
            }
        },
        ConnectionIssue::Other => {
            "Check the TV for an Allow USB debugging? prompt, then check the connection address. Network setup for this model is still unverified."
        }
    }
}
