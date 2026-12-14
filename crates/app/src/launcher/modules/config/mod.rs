//! Config module - edit `config.toml` from the launcher.
//!
//! `;cfg` lists the config sections; each field is a row whose Enter action
//! toggles, picks from a list or edits the value in the search line. Edits
//! apply at once and are written when the user saves (Ctrl+S).

mod bar_preview;
mod choice_page;
mod dock_preview;
mod frame_preview;
mod launcher_preview;
mod layout_page;
mod notification_preview;
mod osd_preview;
mod preview;
mod profile;
pub mod schema;
pub mod section_page;
mod sections;
mod value_page;

use gpui::AppContext;
use ui::IconName;

use self::schema::{ConfigPath, Field};
use self::section_page::SectionPage;
pub(crate) use self::sections::profile_field;
use crate::config::Config;
use crate::launcher::page::{Descriptor, Module, Page, Search};

pub type ConfigModule = SectionPage<Config>;

impl Module for ConfigModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "config",
        name: "Config",
        icon: IconName::GlyphHash,
        description: "Edit config.toml",
        prefix: ";cfg",
        aliases: &[],
        fallback: false,
        search: Some(Search {
            position: 2,
            rows: 3,
        }),
        build: |_, cx| Page::new(cx.new(|cx| ConfigModule::new(ConfigPath::root(), cx))),
        preview: None,
        keys: |c| c.config.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.config, |c| &mut c.config),
    };
}
