//! tdv-gui: configure the TDV 2200 keyboard adapter.
//!
//!     tdv-gui                    open the window
//!     tdv-gui --snapshot DIR     draw each page to DIR/*.png and exit

mod app;
mod keyboard;
mod link;
mod snapshot;

use cpui::Options;

fn main() -> Result<(), cpui::Error> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--snapshot") {
        let dir = args.get(i + 1).map(String::as_str).unwrap_or("snapshots");
        snapshot::run(std::path::Path::new(dir));
        return Ok(());
    }
    let options = Options::new("TDV 2200 adapter").size(1180, 820).min_size(1180, 600);
    cpui::run(options, app::TdvApp::new())
}
