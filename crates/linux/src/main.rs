//! NVRKey (NVIAI Vietnamese Rust Key) for Linux: an IBus input method engine (`ibus-engine-nvrkey`) that types
//! Vietnamese with `nvrkey-app`. ibus-daemon starts it with `--ibus`; `--settings` shows the
//! settings window instead.

// Elsewhere only the tests build the pure modules, without the IBus code that uses them.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

#[cfg(any(target_os = "linux", test))]
mod bus_address;
#[cfg(target_os = "linux")]
mod ibus;
#[cfg(any(target_os = "linux", test))]
mod ibus_types;
#[cfg(any(target_os = "linux", test))]
mod keymap;
#[cfg(any(target_os = "linux", test))]
mod menu;
#[cfg(any(target_os = "linux", test))]
mod output;
#[cfg(target_os = "linux")]
mod system;

#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--help") || has("-h") {
        println!(
            "ibus-engine-nvrkey: NVRKey, a Vietnamese input method for IBus\n\n\
             --ibus       run as an IBus engine (how ibus-daemon starts it)\n\
             --settings   show the settings window\n\
             --diagnose   print what the engine sees, then exit"
        );
        return;
    }
    if has("--settings") {
        if let Err(e) = nvrkey_settings::run(system::store()) {
            eprintln!("NVRKey: {e}");
            std::process::exit(1);
        }
        return;
    }
    if has("--diagnose") {
        diagnose();
        return;
    }
    // with or without `--ibus`: the daemon only talks to us if the component is installed
    if let Err(e) = ibus::run() {
        system::store().log(&format!("cannot run the IBus engine: {e}"));
        std::process::exit(1);
    }
}

/// `--diagnose`: print what the engine sees, then exit.
#[cfg(target_os = "linux")]
fn diagnose() {
    println!("machine id: {:?}", bus_address::machine_id());
    println!("IBus address: {:?}", bus_address::find());
    let store = system::store();
    println!("folder: {}", store.dir().display());
    println!("settings: {:?}", store.load_settings());
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("ibus-engine-nvrkey is an IBus input method engine: it only runs on Linux.");
    std::process::exit(1);
}
