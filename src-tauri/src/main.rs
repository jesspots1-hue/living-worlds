// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `--after <pid>`: this copy was started by a previous one that is
    // restarting itself; wait for it to exit before taking over.
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(pid) = args
            .iter()
            .position(|a| a == "--after")
            .and_then(|i| args.get(i + 1))
            .and_then(|p| p.parse::<u32>().ok())
        {
            desktop_host::win32::wait_for_process_exit(pid, 15_000);
        }
    }
    living_worlds_lib::run()
}
