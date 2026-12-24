//! The pages for one file: its new name, and the application that opens it.

use std::path::PathBuf;

use gpui::{AppContext, Context};
use services::{Application, Target, files};
use ui::IconName;

use super::change;
use crate::launcher::action::{Action, Outcome};
use crate::launcher::content::{Content, EmptyView, Item, Lead, List, Section};
use crate::launcher::modules::apps::app_lead;
use crate::launcher::page::LauncherPage;
use crate::state::{AppState, launch};
use crate::task::on_tokio;

pub struct Rename {
    path: PathBuf,
    pub name: String,
}

impl Rename {
    pub fn new(path: PathBuf) -> Self {
        let name = path.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        Self { path, name }
    }

    fn action(&self, name: &str) -> Action {
        let (path, name) = (self.path.clone(), name.to_string());
        let failed = format!("Could not rename “{}”", files::shown(&self.name));
        Action::new("Rename", move |_, cx| {
            let (path, name) = (path.clone(), name.clone());
            let work = cx.background_spawn(async move {
                let renamed = files::rename(&path, &name);
                renamed.map(Some).map_err(|err| err.to_string())
            });
            change(failed.clone(), work, cx);
            Outcome::Pop
        })
        .icon(IconName::Pencil)
    }
}

impl LauncherPage for Rename {
    fn content(&mut self, query: &str, _cx: &mut Context<Self>) -> Content {
        let list = List::new()
            .filtering(false)
            .title("Rename")
            .placeholder("Type the new name…");
        if query == self.name {
            return list
                .empty(EmptyView::new(files::shown(&self.name)).description("Type the new name"));
        }
        if let Err(why) = files::valid_name(query) {
            return list.empty(EmptyView::new("This name is not possible").description(why));
        }
        list.item(
            Item::new("rename", format!("Rename to “{}”", files::shown(query)))
                .icon(Lead::glyph(IconName::Pencil))
                .action(self.action(query)),
        )
    }
}

pub struct OpenWith {
    path: PathBuf,
    loading: bool,
    content_type: Option<String>,
}

impl OpenWith {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let file = path.clone();
        cx.spawn(async move |this, cx| {
            let found = on_tokio(async move { Ok(files::content_type(&file).await) }).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                this.content_type = found.ok().flatten();
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            path,
            loading: true,
            content_type: None,
        }
    }

    fn item(&self, app: &Application) -> Item {
        let (desktop_file, file) = (app.desktop_file.clone(), self.path.clone());
        Item::new(
            app.desktop_file.to_string_lossy().into_owned(),
            app.name.clone(),
        )
        .icon(app_lead(app, IconName::GlyphRing))
        .keywords(app.keywords.join(" "))
        .action(
            Action::new("Open", move |_, cx| {
                let (desktop_file, file) = (desktop_file.clone(), file.clone());
                launch(Target::File { desktop_file, file }, cx);
                Outcome::Close
            })
            .icon(IconName::ExternalLink),
        )
    }
}

impl LauncherPage for OpenWith {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let list = List::new()
            .title("Open With")
            .placeholder("Search applications…")
            .unit("application")
            .loading(self.loading);
        // The recommended ones would push the rows down under a fast Enter.
        if self.loading {
            return list;
        }
        let apps = AppState::applications(cx);
        let (best, others): (Vec<_>, Vec<_>) = apps
            .all()
            .iter()
            .filter(|app| app.takes_file())
            .partition(|app| {
                let declared = |kind| app.mime_types.contains(kind);
                self.content_type.as_ref().is_some_and(declared)
            });
        list.by_name()
            .section(Section::new("Recommended").items(best.into_iter().map(|app| self.item(app))))
            .section(
                Section::new("Applications").items(others.into_iter().map(|app| self.item(app))),
            )
    }
}
