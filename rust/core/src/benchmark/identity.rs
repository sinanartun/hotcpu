//! Which computer a score belongs to on the leaderboard, without telling its serial numbers.

use sha2::{Digest, Sha256};

/// The same as in the C# program, so that a computer keeps its place on the leaderboard. Without
/// serial numbers the name of the computer has to do.
fn hash(cpu: &str, board: &str, system: &str, computer_name: &str) -> String {
    let (cpu, board, system) = (normalized(cpu), normalized(board), normalized(system));
    let parts = if board.is_empty() && system.is_empty() {
        let processors = std::thread::available_parallelism().map_or(1, usize::from);
        format!("hotcpu-v1|{cpu}|{}|{processors}", normalized(computer_name))
    } else {
        format!("hotcpu-v1|{cpu}|{board}|{system}")
    };
    Sha256::digest(parts).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Nothing for texts that many computers have.
fn normalized(text: &str) -> String {
    let text = crate::text::fold(text.trim());
    let is_empty = matches!(
        text.as_str(),
        "DEFAULT STRING"
            | "TO BE FILLED BY O.E.M."
            | "NONE"
            | "00000000-0000-0000-0000-000000000000"
            | "FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF"
    );
    if is_empty { String::new() } else { text }
}

/// Asks Windows, which takes a moment, until it has answered once. An error when Windows does not
/// answer: an id without the serial numbers would be another computer on the leaderboard.
#[cfg(windows)]
pub fn machine_id() -> Result<&'static str, crate::log::Problem> {
    use std::sync::OnceLock;

    static ID: OnceLock<String> = OnceLock::new();
    if let Some(id) = ID.get() {
        return Ok(id);
    }
    let id = ask().map_err(crate::log::Problem::from).inspect_err(|problem| {
        crate::log::error("Benchmark", "Asking for the hardware failed", problem);
    })?;
    Ok(ID.get_or_init(|| id))
}

#[cfg(windows)]
fn ask() -> windows::core::Result<String> {
    let wmi = super::wmi::Wmi::connect()?;
    let first = |class: &str, property: &str| {
        let rows = wmi.query(class, &[property])?;
        let found = rows.into_iter().flatten().find(|value| !crate::text::is_blank(value));
        Ok::<_, windows::core::Error>(found.unwrap_or_default())
    };
    Ok(hash(
        &first("Win32_Processor", "ProcessorId")?,
        &first("Win32_BaseBoard", "SerialNumber")?,
        &first("Win32_ComputerSystemProduct", "UUID")?,
        &std::env::var("COMPUTERNAME").unwrap_or_default(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_the_one_of_the_csharp_program() {
        let id = "b6dcd238a10f66685a27ac44745c0351a7675c12d337292d7ad17e3f8c9802c3";
        assert_eq!(hash("BFEBFBFF000B0671", "MB-111", "UUID-AAA", ""), id);
        assert_eq!(hash("bfebfbff000b0671", " mb-111 ", "uuid-aaa", "PC"), id);
        assert_ne!(hash("BFEBFBFF000B0671", "MB-222", "UUID-BBB", ""), id);
    }

    #[test]
    fn without_serial_numbers_the_name_counts() {
        let id = |name| hash("CPU", "Default string", "00000000-0000-0000-0000-000000000000", name);
        assert_eq!(id("Anna-PC"), hash("CPU", "", "", "ANNA-PC"));
        assert_ne!(id("Anna-PC"), id("Berta-PC"));
    }

    /// Only the beginning, to hold against `HotCPU.RustCompare windows`.
    #[cfg(windows)]
    #[test]
    #[ignore = "shows the state of this computer"]
    fn id_of_this_computer() {
        println!("machine id starts with {}", &machine_id().unwrap()[..6]);
    }
}
