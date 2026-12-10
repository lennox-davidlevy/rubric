//! Chromium's helper processes for the page (`browser_subprocess_path`): CEF runs the process
//! type its command line names, and the exit code is CEF's.

fn main() -> std::process::ExitCode {
    let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
    let args = cef::args::Args::new();
    let code = cef::execute_process(Some(args.as_main_args()), None, std::ptr::null_mut());
    (code.clamp(0, 255) as u8).into()
}
