//! Calculator module: `= 2 * (3 + 4)` lists the result, its steps and the
//! results copied before. Enter copies the result.

pub mod config;
mod eval;

use std::collections::VecDeque;

use gpui::{App, ClipboardItem, Context, Global, SharedString};
use ui::{ChipStyle, IconName};

use self::config::CalculatorConfig;
use self::eval::{Evaluation, evaluate, format_number};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};

const GLYPH: IconName = IconName::GlyphSoftCross;
const HISTORY: usize = 20;

pub fn descriptor(config: &CalculatorConfig) -> ModuleDescriptor {
    let prefix = config.prefix.clone();
    ModuleDescriptor::new(
        ModuleMeta {
            id: "calculator",
            prefix: config.prefix.clone().into(),
            name: "Calculator",
            icon: GLYPH,
            description: "Evaluate arithmetic: + - * / % ^ ( )",
            default: false,
            in_help: true,
        },
        move |_| CalculatorModule {
            prefix: prefix.clone(),
        },
    )
}

/// Expressions whose result was copied, newest first, for this session.
#[derive(Default)]
struct History(VecDeque<(String, String)>);

impl Global for History {}

fn remember(expression: String, result: String, cx: &mut App) {
    let history = &mut cx.default_global::<History>().0;
    history.retain(|(seen, _)| *seen != expression);
    history.push_front((expression, result));
    history.truncate(HISTORY);
}

pub struct CalculatorModule {
    prefix: String,
}

fn copy_result(expression: String, result: String) -> Action {
    Action::new("Copy Result", move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(result.clone()));
        remember(expression.clone(), result.clone(), cx);
        Outcome::Close
    })
    .icon(IconName::Copy)
}

fn inspector(expression: &str, eval: &Evaluation) -> Inspector {
    let Ok(value) = eval.result else {
        let error = eval.result.err().unwrap_or("Error");
        return Inspector::new(error)
            .tag("error", ChipStyle::Error)
            .subtitle(format!("In {expression}"));
    };
    let result = format_number(value);
    let kind = if value.fract() == 0. {
        "integer"
    } else {
        "decimal"
    };
    let actions = ActionPanel::new().action(copy_result(expression.into(), result.clone()));
    Inspector::new(result.clone())
        .hero(Hero::Number {
            glyph: GLYPH,
            expression: expression.to_string().into(),
            steps: eval
                .steps
                .iter()
                .map(|step| SharedString::from(format!("= {step}")))
                .collect(),
            result: result.into(),
        })
        .subtitle(format!("Result of {expression}"))
        .fact("Expression", expression.to_string())
        .fact("Steps", eval.steps.len().to_string())
        .fact("Result", format_number(value))
        .fact("Type", kind)
        .related(action_rows(&actions))
}

fn value_of(expression: &str) -> String {
    match evaluate(expression).result {
        Ok(value) => format_number(value),
        Err(_) => "error".into(),
    }
}

impl LauncherPage for CalculatorModule {
    fn content(&mut self, query: &str, cx: &mut Context<Self>) -> Content {
        let expression = query.trim().to_string();
        let mut list = List::new()
            .filtering(false)
            .placeholder("Type an expression, e.g. 2 * (3 + 4)")
            .empty(
                EmptyView::new("Type an expression")
                    .description("+ - * / % ^ ( ), pi and e; Enter copies the result"),
            );

        if !expression.is_empty() {
            let eval = evaluate(&expression);
            let inspector = inspector(&expression, &eval);
            let actions = match eval.result {
                Ok(value) => {
                    ActionPanel::new().action(copy_result(expression.clone(), format_number(value)))
                }
                Err(_) => ActionPanel::new(),
            };
            let meta = match eval.result {
                Ok(value) => Meta::text(format_number(value)),
                Err(err) => Meta::text(err),
            };
            list = list
                .count(if eval.result.is_ok() {
                    "1 result"
                } else {
                    "no result"
                })
                .section(
                    Section::new("Result").item(
                        Item::new("result", expression.clone())
                            .icon(Lead::glyph(GLYPH))
                            .meta(meta)
                            .actions(actions.clone())
                            .inspector(inspector.clone()),
                    ),
                )
                .section(
                    Section::new("Steps").items(eval.steps.iter().enumerate().map(|(ix, step)| {
                        Item::new(format!("step:{ix}"), step.clone())
                            .icon(Lead::glyph(IconName::GlyphCircle))
                            .meta(Meta::text(value_of(step)))
                            .actions(actions.clone())
                            .inspector(inspector.clone())
                    })),
                );
        }

        let history = cx
            .try_global::<History>()
            .map(|history| history.0.clone())
            .unwrap_or_default();
        let prefix = self.prefix.clone();
        list.section(
            Section::new("History").items(history.into_iter().enumerate().map(
                |(ix, (expression, result))| {
                    let query = format!("{prefix}{expression}");
                    Item::new(format!("history:{ix}"), expression.clone())
                        .icon(Lead::glyph(GLYPH))
                        .meta(Meta::text(result.clone()))
                        .inspector(inspector_for_history(&expression))
                        .action(
                            Action::new("Use Expression", move |_, _| {
                                Outcome::SetQuery(query.clone())
                            })
                            .icon(IconName::CornerDownLeft),
                        )
                        .action(copy_result(expression, result))
                },
            )),
        )
    }
}

fn inspector_for_history(expression: &str) -> Inspector {
    inspector(expression, &evaluate(expression))
}
