mod eval;

use gpui::{App, AppContext, ClipboardItem, Context, Global, SharedString};
use ui::{IconName, Level};

use self::eval::{Evaluation, evaluate, format_number};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page, Search};

const GLYPH: IconName = IconName::GlyphSoftCross;
const HISTORY: usize = 20;

impl Module for CalculatorModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "calculator",
        name: "Calculator",
        icon: GLYPH,
        description: "Evaluate arithmetic: + - * / % ^ ( )",
        prefix: "=",
        aliases: &[],
        fallback: false,
        search: Some(Search {
            position: 1,
            rows: 1,
        }),
        build: |_, cx| Page::new(cx.new(|_| CalculatorModule)),
        preview: None,
        keys: |c| c.calculator.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.calculator, |c| &mut c.calculator),
    };
}

#[derive(Default)]
struct History(services::Recent<(String, String), HISTORY>);

impl Global for History {}

fn remember(expression: String, result: String, cx: &mut App) {
    cx.default_global::<History>()
        .0
        .push_by((expression, result), |old, new| old.0 == new.0);
}

pub struct CalculatorModule;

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
            .tag("error", Level::Error)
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

fn actions(expression: &str, eval: &Evaluation) -> ActionPanel {
    match eval.result {
        Ok(value) => {
            ActionPanel::new().action(copy_result(expression.into(), format_number(value)))
        }
        Err(_) => ActionPanel::new(),
    }
}

fn result_item(expression: &str, eval: &Evaluation) -> Item {
    let meta = match eval.result {
        Ok(value) => Meta::text(format_number(value)),
        Err(err) => Meta::text(err),
    };
    Item::new("result", expression.to_string())
        .icon(Lead::glyph(GLYPH))
        .meta(meta)
        .actions(actions(expression, eval))
        .inspector(inspector(expression, eval))
}

/// A number and an operator, so a plain word or a lone number is no sum,
/// and not only digit groups joined by `-`, as in a date or a phone number.
fn is_arithmetic(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
        && text.chars().any(|c| "+-*/%^".contains(c))
        && !text.chars().all(|c| c.is_ascii_digit() || c == '-')
}

fn value_of(expression: &str) -> String {
    match evaluate(expression).result {
        Ok(value) => format_number(value),
        Err(_) => "error".into(),
    }
}

impl LauncherPage for CalculatorModule {
    fn search(&mut self, query: &str, _cx: &mut Context<Self>) -> Option<Section> {
        let expression = query.trim();
        let eval = evaluate(expression);
        (is_arithmetic(expression) && eval.result.is_ok()).then(|| {
            Section::new("Calculator")
                .exact()
                .item(result_item(expression, &eval))
        })
    }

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
            let actions = actions(&expression, &eval);
            list = list
                .count(if eval.result.is_ok() {
                    "1 result"
                } else {
                    "no result"
                })
                .section(Section::new("Result").item(result_item(&expression, &eval)))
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
            .map(|history| history.0.to_vec())
            .unwrap_or_default();
        list.section(
            Section::new("History").items(history.into_iter().enumerate().map(
                |(ix, (expression, result))| {
                    Item::new(format!("history:{ix}"), expression.clone())
                        .icon(Lead::glyph(GLYPH))
                        .meta(Meta::text(result.clone()))
                        .inspector(inspector_for_history(&expression))
                        .action(
                            Action::new("Use Expression", {
                                let expression = expression.clone();
                                move |_, _| Outcome::open::<CalculatorModule>(expression.clone())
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

#[cfg(test)]
mod tests {
    use super::is_arithmetic;

    #[test]
    fn only_a_sum_answers_in_the_universal_search() {
        assert!(is_arithmetic("2*48+12"));
        assert!(is_arithmetic("2 + 3 * 4"));
        assert!(!is_arithmetic("term"));
        assert!(!is_arithmetic("2024"));
        assert!(!is_arithmetic("pi"));
        assert!(!is_arithmetic("2024-11-02"));
        assert!(!is_arithmetic("555-1234"));
        assert!(is_arithmetic("10 - 3"));
    }
}
