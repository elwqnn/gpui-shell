//! WiFi section for the Control Center.
//!
//! Owns the network list and the connect and password flow. It lives only
//! while the section is expanded, so its prompt state goes with it. Connect
//! progress and failures come from the service's `wifi_attempt`.

use std::rc::Rc;

use gpui::{AnyElement, Context, FocusHandle, KeyDownEvent, Window, prelude::*};
use services::{AccessPoint, NetworkCommand, NetworkData, WifiAttempt, WifiAttemptStatus};
use ui::patterns::Handler;
use ui::patterns::control_center::{
    NetworkRow, NetworkState, PasswordPrompt, Scan, card, scan_button,
};
use ui::{EmptyState, InputBuffer, PanelHeader, render_masked_input_line, v_flex};

use crate::icons;
use crate::keybinds::{
    Backspace, Cancel, Confirm, CursorLeft, CursorRight, DeleteWordBack, SelectAll, SelectLeft,
    SelectRight, SelectWordLeft, SelectWordRight, WordLeft, WordRight,
};
use crate::state::{AppState, watch};

pub struct WifiSection {
    focus_handle: FocusHandle,
    /// Gets focus back when the prompt closes.
    parent_focus: FocusHandle,
    prompt: Option<Prompt>,
    /// Applied on the next render, which has the window.
    pending_focus: Option<PendingFocus>,
    /// The attempt last reacted to, so only a new outcome opens the prompt.
    seen_attempt: Option<WifiAttempt>,
}

struct Prompt {
    ssid: String,
    input: InputBuffer,
}

enum PendingFocus {
    Prompt,
    Parent,
}

impl WifiSection {
    pub fn new(parent_focus: FocusHandle, cx: &mut Context<Self>) -> Self {
        let network = AppState::network(cx);
        let attempt = network.get().wifi_attempt;
        // An outcome left from an earlier visit; a running attempt keeps going.
        if attempt
            .as_ref()
            .is_some_and(|a| a.status != WifiAttemptStatus::Connecting)
        {
            network.dispatch(NetworkCommand::DismissWifiAttempt);
        }
        watch(cx, network.subscribe(), |this, data, cx| {
            this.on_network(&data);
            cx.notify();
        });

        Self {
            focus_handle: cx.focus_handle(),
            parent_focus,
            prompt: None,
            pending_focus: None,
            seen_attempt: attempt,
        }
    }

    fn on_network(&mut self, data: &NetworkData) {
        if let Some(prompt) = &self.prompt
            && connected_ssid(data).as_deref() == Some(prompt.ssid.as_str())
        {
            self.close_prompt();
        }

        if data.wifi_attempt == self.seen_attempt {
            return;
        }
        self.seen_attempt = data.wifi_attempt.clone();

        // The key was missing or rejected: ask, unless already asking.
        if let Some(WifiAttempt {
            ssid,
            status: WifiAttemptStatus::NeedsPassword,
        }) = &data.wifi_attempt
            && self.prompt.as_ref().is_none_or(|p| &p.ssid != ssid)
            && data
                .wireless_access_points
                .iter()
                .any(|ap| &ap.ssid == ssid && !ap.public)
        {
            self.open_prompt(ssid.clone());
        }
    }

    fn open_prompt(&mut self, ssid: String) {
        self.prompt = Some(Prompt {
            ssid,
            input: InputBuffer::default(),
        });
        self.pending_focus = Some(PendingFocus::Prompt);
    }

    fn close_prompt(&mut self) {
        if self.prompt.take().is_some() {
            self.pending_focus = Some(PendingFocus::Parent);
        }
    }

    fn cancel_prompt(&mut self, cx: &mut Context<Self>) {
        self.close_prompt();
        AppState::network(cx).dispatch(NetworkCommand::DismissWifiAttempt);
        cx.notify();
    }

    fn select_network(&mut self, ap: &AccessPoint, cx: &mut Context<Self>) {
        if !ap.public && !ap.known {
            self.open_prompt(ap.ssid.clone());
        } else {
            self.close_prompt();
            // Known networks connect with NM's saved credentials.
            AppState::network(cx).dispatch(NetworkCommand::Connect {
                ssid: ap.ssid.clone(),
                password: None,
            });
        }
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let network = AppState::network(cx);
        let Some(prompt) = &self.prompt else {
            return;
        };
        if prompt.input.is_empty() || is_connecting(&network.get(), &prompt.ssid) {
            return;
        }
        network.dispatch(NetworkCommand::Connect {
            ssid: prompt.ssid.clone(),
            password: Some(prompt.input.text().to_string()),
        });
    }

    fn edit(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut InputBuffer)) {
        if let Some(prompt) = &mut self.prompt {
            edit(&mut prompt.input);
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.control || keystroke.modifiers.alt {
            return;
        }
        let ch = keystroke
            .key_char
            .as_ref()
            .and_then(|s| s.chars().next())
            .or_else(|| {
                let mut chars = keystroke.key.chars();
                chars.next().filter(|_| chars.next().is_none())
            });
        if let Some(ch) = ch.filter(|ch| !ch.is_control()) {
            self.edit(cx, |input| input.insert_str(&ch.to_string()));
        }
    }
}

impl Render for WifiSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.pending_focus.take() {
            Some(PendingFocus::Prompt) => self.focus_handle.focus(window, cx),
            Some(PendingFocus::Parent) => self.parent_focus.focus(window, cx),
            None => {}
        }

        let network = AppState::network(cx).get();
        // The prompt takes the whole section, so the list cannot reorder
        // under it.
        if self.prompt.is_some() {
            return self.render_prompt(&network, cx);
        }

        let connected = connected_ssid(&network);
        let service = AppState::network(cx).clone();
        let command = |command: NetworkCommand| -> Handler {
            let service = service.clone();
            Rc::new(move |_, _| service.dispatch(command.clone()))
        };

        let mut aps = network.wireless_access_points.clone();
        aps.sort_by_key(|ap| {
            (
                connected.as_ref() != Some(&ap.ssid),
                std::cmp::Reverse(ap.strength),
            )
        });
        let entity = cx.entity().downgrade();
        let rows: Vec<NetworkRow> = aps
            .into_iter()
            .map(|ap| {
                let attempt = network
                    .wifi_attempt
                    .as_ref()
                    .filter(|a| a.ssid == ap.ssid)
                    .map(|a| &a.status);
                let state = if connected.as_ref() == Some(&ap.ssid) {
                    NetworkState::Connected
                } else {
                    match attempt {
                        Some(WifiAttemptStatus::Connecting) => NetworkState::Connecting,
                        // Open networks get no prompt, so say it here.
                        Some(_) => NetworkState::Failed,
                        None if ap.known => NetworkState::Saved,
                        None if !ap.public => NetworkState::Secured,
                        None => NetworkState::Open,
                    }
                };
                let selectable =
                    !matches!(state, NetworkState::Connected | NetworkState::Connecting);
                let entity = entity.clone();
                let select = ap.clone();
                NetworkRow {
                    id: format!("wifi-{}", ap.ssid).into(),
                    signal: icons::wifi_signal_icon(ap.strength),
                    state,
                    hovered: false,
                    on_click: selectable.then(|| -> Handler {
                        Rc::new(move |_, cx| {
                            entity
                                .update(cx, |this, cx| this.select_network(&select, cx))
                                .ok();
                        })
                    }),
                    on_disconnect: Some(command(NetworkCommand::Disconnect(ap.ssid.clone()))),
                    on_forget: (ap.known && state != NetworkState::Connecting)
                        .then(|| command(NetworkCommand::Forget(ap.ssid.clone()))),
                    ssid: ap.ssid.into(),
                }
            })
            .collect();

        let refresh = scan_button(
            "wifi-refresh",
            if network.scanning {
                Scan::Spinning
            } else {
                Scan::Idle
            },
            Some(command(NetworkCommand::RequestScan)),
        );
        card(cx)
            .child(PanelHeader::new("WiFi").child(refresh))
            .map(|card| match (network.wifi_enabled, rows.is_empty()) {
                (false, _) => card.child(EmptyState::new("WiFi is off")),
                (true, true) => card.child(EmptyState::new("No networks found")),
                (true, false) => card.child(v_flex().children(rows)),
            })
            .into_any_element()
    }
}

impl WifiSection {
    /// Password view, shown in place of the network list.
    fn render_prompt(&self, network: &NetworkData, cx: &mut Context<Self>) -> AnyElement {
        let Some(prompt) = &self.prompt else {
            return card(cx).into_any_element();
        };
        let attempt = network
            .wifi_attempt
            .as_ref()
            .filter(|a| a.ssid == prompt.ssid)
            .map(|a| &a.status);
        let ap = network
            .wireless_access_points
            .iter()
            .find(|ap| ap.ssid == prompt.ssid);
        let connecting = attempt == Some(&WifiAttemptStatus::Connecting);
        let known = ap.is_some_and(|ap| ap.known);
        let error = match attempt {
            Some(WifiAttemptStatus::NeedsPassword) if known => {
                Some("The saved password was not accepted".to_string())
            }
            Some(WifiAttemptStatus::NeedsPassword) => Some("Wrong or missing password".to_string()),
            Some(WifiAttemptStatus::Failed(message)) => Some(message.clone()),
            _ => None,
        };
        let detail = match ap {
            Some(ap) => format!("Secured · signal {}%", ap.strength),
            None => "Out of range".to_string(),
        };
        let entity = cx.entity().downgrade();
        let on = |action: fn(&mut Self, &mut Context<Self>)| -> Handler {
            let entity = entity.clone();
            Rc::new(move |_, cx| {
                entity.update(cx, action).ok();
            })
        };

        card(cx)
            .id("wifi-password")
            .track_focus(&self.focus_handle)
            .key_context("WifiPassword")
            .on_action(
                cx.listener(|this, _: &Backspace, _, cx| this.edit(cx, InputBuffer::backspace)),
            )
            .on_action(cx.listener(|this, _: &DeleteWordBack, _, cx| {
                this.edit(cx, InputBuffer::delete_word_back)
            }))
            .on_action(
                cx.listener(|this, _: &CursorLeft, _, cx| this.edit(cx, |i| i.move_left(false))),
            )
            .on_action(
                cx.listener(|this, _: &CursorRight, _, cx| this.edit(cx, |i| i.move_right(false))),
            )
            .on_action(
                cx.listener(|this, _: &WordLeft, _, cx| this.edit(cx, |i| i.move_word_left(false))),
            )
            .on_action(
                cx.listener(|this, _: &WordRight, _, cx| {
                    this.edit(cx, |i| i.move_word_right(false))
                }),
            )
            .on_action(cx.listener(|this, _: &SelectWordLeft, _, cx| {
                this.edit(cx, |i| i.move_word_left(true))
            }))
            .on_action(cx.listener(|this, _: &SelectWordRight, _, cx| {
                this.edit(cx, |i| i.move_word_right(true))
            }))
            .on_action(
                cx.listener(|this, _: &SelectLeft, _, cx| this.edit(cx, |i| i.move_left(true))),
            )
            .on_action(
                cx.listener(|this, _: &SelectRight, _, cx| this.edit(cx, |i| i.move_right(true))),
            )
            .on_action(
                cx.listener(|this, _: &SelectAll, _, cx| this.edit(cx, InputBuffer::select_all)),
            )
            .on_action(cx.listener(|this, _: &Cancel, _, cx| this.cancel_prompt(cx)))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.submit(cx)))
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, _, cx| this.on_key_down(event, cx)),
            )
            .child(PasswordPrompt {
                ssid: prompt.ssid.clone().into(),
                detail: detail.into(),
                field: render_masked_input_line(&prompt.input, "Password", '•', cx),
                error: error.map(Into::into),
                connecting,
                can_submit: !connecting && !prompt.input.is_empty(),
                on_cancel: Some(on(Self::cancel_prompt)),
                on_connect: Some(on(Self::submit)),
            })
            .into_any_element()
    }
}

/// SSID of the active WiFi connection.
fn connected_ssid(data: &NetworkData) -> Option<String> {
    data.active_connections.iter().find_map(|c| match c {
        services::ActiveConnectionInfo::WiFi { name, .. } => Some(name.clone()),
        _ => None,
    })
}

fn is_connecting(data: &NetworkData, ssid: &str) -> bool {
    data.wifi_attempt
        .as_ref()
        .is_some_and(|a| a.ssid == ssid && a.status == WifiAttemptStatus::Connecting)
}
