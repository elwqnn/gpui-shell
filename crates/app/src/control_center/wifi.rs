//! WiFi section for the Control Center.
//!
//! Owns the network list and the connect and password flow. It lives only
//! while the section is expanded, so its prompt state goes with it. Connect
//! progress and failures come from the service's `wifi_attempt`.

use std::rc::Rc;

use gpui::{AnyElement, Context, Entity, Focusable, Subscription, Window, div, prelude::*};
use services::{AccessPoint, NetworkCommand, NetworkData, WifiAttempt, WifiAttemptStatus};
use ui::Handler;
use ui::patterns::control_center::{
    NetworkRow, NetworkState, PasswordPrompt, WifiCard, password_card, wifi_card,
};
use ui::{StyledExt, TextField, TextRole};

use crate::keybinds::{Cancel, Confirm};
use crate::state::{AppState, Command, Watched};
use crate::status::{connection, icons};

pub struct WifiSection {
    network: Watched<NetworkData>,
    prompt: Option<Prompt>,
    /// Focus the prompt on the next render, which has the window.
    focus_prompt: bool,
    /// The attempt last reacted to, so only a new outcome opens the prompt.
    seen_attempt: Option<WifiAttempt>,
}

struct Prompt {
    ssid: String,
    field: Entity<TextField>,
    _observe: Subscription,
}

impl WifiSection {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let network = Watched::new_with(
            cx,
            AppState::network,
            |this| &mut this.network,
            |this, _, cx| {
                let data = NetworkData::clone(&this.network);
                this.on_network(&data, cx);
            },
        );
        let attempt = network.wifi_attempt.clone();
        // An outcome left from an earlier visit; a running attempt keeps going.
        if attempt
            .as_ref()
            .is_some_and(|a| a.status != WifiAttemptStatus::Connecting)
        {
            AppState::network(cx).dispatch(NetworkCommand::DismissWifiAttempt);
        }

        Self {
            network,
            prompt: None,
            focus_prompt: false,
            seen_attempt: attempt,
        }
    }

    fn on_network(&mut self, data: &NetworkData, cx: &mut Context<Self>) {
        if let Some(prompt) = &self.prompt
            && data.wifi_ssid() == Some(prompt.ssid.as_str())
        {
            self.prompt = None;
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
            self.open_prompt(ssid.clone(), cx);
        }
    }

    fn open_prompt(&mut self, ssid: String, cx: &mut Context<Self>) {
        let field = cx.new(|cx| {
            TextField::new(cx)
                .bare()
                .masked('•')
                .placeholder("Password")
        });
        // The Connect button follows the field's emptiness.
        let _observe = cx.observe(&field, |_, _, cx| cx.notify());
        self.prompt = Some(Prompt {
            ssid,
            field,
            _observe,
        });
        self.focus_prompt = true;
    }

    fn cancel_prompt(&mut self, cx: &mut Context<Self>) {
        self.prompt = None;
        AppState::network(cx).dispatch(NetworkCommand::DismissWifiAttempt);
        cx.notify();
    }

    fn select_network(&mut self, ap: &AccessPoint, cx: &mut Context<Self>) {
        if !ap.public && !ap.known {
            self.open_prompt(ap.ssid.clone(), cx);
        } else {
            self.prompt = None;
            // Known networks connect with NM's saved credentials.
            AppState::network(cx).dispatch(NetworkCommand::Connect {
                ssid: ap.ssid.clone(),
                password: None,
                hidden: false,
            });
        }
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = &self.prompt else {
            return;
        };
        let password = prompt.field.read(cx).committed();
        if password.is_empty() || is_connecting(&self.network, &prompt.ssid) {
            return;
        }
        AppState::network(cx).dispatch(NetworkCommand::Connect {
            ssid: prompt.ssid.clone(),
            password: Some(password),
            hidden: false,
        });
    }
}

impl Render for WifiSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_prompt)
            && let Some(prompt) = &self.prompt
        {
            prompt.field.focus_handle(cx).focus(window, cx);
        }

        let network = &*self.network;
        // The prompt takes the whole section, so the list cannot reorder
        // under it.
        if self.prompt.is_some() {
            return self.render_prompt(network, window, cx);
        }

        let connected = network.wifi_ssid();
        let service = AppState::network(cx).clone();
        let command = |command: NetworkCommand| service.command(command);

        let mut aps = network.wireless_access_points.clone();
        aps.sort_by_key(|ap| {
            (
                connected != Some(ap.ssid.as_str()),
                std::cmp::Reverse(ap.strength),
            )
        });
        let entity = cx.entity().downgrade();
        let rows: Vec<NetworkRow> = aps
            .into_iter()
            .map(|ap| {
                let state = connection::ap_state(&ap, network.wifi_attempt.as_ref(), connected);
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

        wifi_card(
            WifiCard {
                enabled: network.wifi_enabled,
                scanning: network.scanning,
                on_scan: Some(command(NetworkCommand::RequestScan)),
                networks: rows,
            },
            cx,
        )
        .into_any_element()
    }
}

impl WifiSection {
    /// Password view, shown in place of the network list.
    fn render_prompt(
        &self,
        network: &NetworkData,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(prompt) = &self.prompt else {
            return div().into_any_element();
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
            Some(ap) => format!("Secured · signal {}", ui::format::percent(ap.strength)),
            None => "Out of range".to_string(),
        };
        let entity = cx.entity().downgrade();
        let on = |action: fn(&mut Self, &mut Context<Self>)| -> Handler {
            let entity = entity.clone();
            Rc::new(move |_, cx| {
                entity.update(cx, action).ok();
            })
        };

        let empty = prompt.field.read(cx).value().is_empty();
        let card = password_card(
            PasswordPrompt {
                ssid: prompt.ssid.clone().into(),
                detail: detail.into(),
                field: div()
                    .w_full()
                    .when(!empty, |el| el.text_role(TextRole::DataMd))
                    .child(prompt.field.clone())
                    .into_any_element(),
                focused: prompt.field.focus_handle(cx).is_focused(window),
                error: error.map(Into::into),
                connecting,
                can_submit: !connecting && !empty,
                on_cancel: Some(on(Self::cancel_prompt)),
                on_connect: Some(on(Self::submit)),
            },
            cx,
        );
        card.id("wifi-password")
            .key_context("WifiPassword")
            .on_action(cx.listener(|this, _: &Cancel, _, cx| this.cancel_prompt(cx)))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.submit(cx)))
            .into_any_element()
    }
}

fn is_connecting(data: &NetworkData, ssid: &str) -> bool {
    data.wifi_attempt
        .as_ref()
        .is_some_and(|a| a.ssid == ssid && a.status == WifiAttemptStatus::Connecting)
}
