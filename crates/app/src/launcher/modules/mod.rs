//! Built-in launcher modules.

pub mod apps;
pub mod calculator;
pub mod capture;
pub mod clipboard;
pub mod config;
pub mod mpris;
pub mod services;
pub mod shell;
pub mod sysinfo;
pub mod theme;
pub mod wallpaper;
pub mod web;
pub mod workspaces;

use super::page::{Descriptor, Module};

/// Every module, in the order of the home MODULES list. A new module is a
/// directory here, a line below and its `ModulesConfig` field.
pub static REGISTRY: [Descriptor; 13] = [
    apps::AppsModule::DESCRIPTOR,
    shell::ShellModule::DESCRIPTOR,
    web::WebSearchModule::DESCRIPTOR,
    workspaces::WorkspacesModule::DESCRIPTOR,
    wallpaper::WallpaperModule::DESCRIPTOR,
    theme::ThemeModule::DESCRIPTOR,
    services::ServicesModule::DESCRIPTOR,
    sysinfo::SysInfoModule::DESCRIPTOR,
    mpris::MprisModule::DESCRIPTOR,
    calculator::CalculatorModule::DESCRIPTOR,
    clipboard::ClipboardModule::DESCRIPTOR,
    capture::CaptureModule::DESCRIPTOR,
    config::ConfigModule::DESCRIPTOR,
];
