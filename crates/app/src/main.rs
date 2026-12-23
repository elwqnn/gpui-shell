//! GPUi Shell - A Wayland status bar built with GPUI.
//!
//! Supports single-instance mode: if the app is already running,
//! subsequent invocations will signal the existing instance to open the launcher.
//!
//! Usage:
//!   gpuishell              - Start the shell or open launcher if already running
//!   gpuishell --input "x"  - Open launcher with prefilled input
//!   gpuishell --validate   - Check the config files and exit
//!   gpuishell --toggle control-center - Open or close a panel, or show an OSD

use crate::ipc::IpcSubscriber;
use anyhow::Context as _;
use assets::Assets;
use gpui::QuitMode;
use gpui_platform::application;
use tracing_subscriber::EnvFilter;

mod args;
mod bar;
pub mod config;
pub mod control_center;
pub mod dock;
#[cfg(test)]
mod docs;
pub(crate) mod frame;
mod http;
mod ipc;
mod keybinds;
pub mod launcher;
pub mod notification;
pub mod osd;
pub mod state;
mod status;
mod task;
mod windows;

/// Fixed thresholds: glibc raises its own after one large block is freed, and
/// then keeps hundreds of MB of decoded images in the heap.
#[cfg(target_env = "gnu")]
fn return_freed_memory() {
    unsafe extern "C" {
        safe fn mallopt(param: i32, value: i32) -> i32;
    }
    const M_TRIM_THRESHOLD: i32 = -1;
    const M_MMAP_THRESHOLD: i32 = -3;
    mallopt(M_MMAP_THRESHOLD, 256 * 1024);
    mallopt(M_TRIM_THRESHOLD, 256 * 1024);
}

fn main() -> anyhow::Result<()> {
    #[cfg(target_env = "gnu")]
    return_freed_memory();
    run()
}

#[tokio::main]
async fn run() -> anyhow::Result<()> {
    // gpui's loop is one endless poll, in which tokio's budget never refills.
    tokio::task::unconstrained(start()).await
}

async fn start() -> anyhow::Result<()> {
    #[cfg(not(target_os = "linux"))]
    compile_error!("This application requires a Linux system with Wayland.");

    // Initialize tracing with RUST_LOG env var support
    tracing_subscriber::fmt()
        .with_env_filter(
            // gpui logs "window not found" for each event that reaches a closed surface.
            EnvFilter::builder().parse_lossy(format!(
                "error,gpui::window=off,{}",
                std::env::var("RUST_LOG").unwrap_or_default()
            )),
        )
        .init();

    // Parse command-line arguments
    let args = args::Args::parse();

    // Before the single-instance check: a running shell must not swallow this.
    if args.validate {
        std::process::exit(if config::validate() { 0 } else { 1 });
    }

    // Try to acquire single-instance lock or signal existing instance.
    // Secondary path exits immediately after signaling the primary instance.
    let Some(ipc) = IpcSubscriber::init(&args) else {
        return Ok(());
    };

    // Initialize services (requires async)
    let services = state::init_services()
        .await
        .context("Failed to initialize services")?;

    // Create and run the GPUI application
    let http_client =
        http::ReqwestClient::new("gpuishell").context("Failed to build the HTTP client")?;
    let app = application()
        // Unplugging the only output closes every window.
        .with_quit_mode(QuitMode::Explicit)
        .with_assets(Assets {})
        .with_http_client(http_client);
    app.run(move |cx| {
        if let Err(err) = Assets.load_fonts(cx) {
            tracing::warn!("Failed to load the UI fonts: {err:#}");
        }
        config::Config::init(cx);
        // Registers the TextField / Menu keybindings the component set needs.
        ui::init(cx);
        windows::ShellWindows::init(cx);
        state::AppState::init(services, cx);

        // Register keybindings
        keybinds::register(cx);

        // The frame, bar and dock, in that order.
        bar::init(cx);
        notification::init(cx);
        osd::init(cx);
        status::battery::init(cx);
        status::failure::init(cx);
        launcher::init(cx);

        // Now that the notification service is up, say what didn't parse.
        config::report_load_errors(cx);

        ipc.start(cx);
    });
    Ok(())
}
