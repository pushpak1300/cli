//! The questions `laravel new` asks, with the framework's prompt theme. Pressing Ctrl+C or Esc
//! cancels the command.

use anyhow::Result;

/// The developer cancelled a question.
#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the command was cancelled")
    }
}

impl std::error::Error for Cancelled {}

fn answered<T>(answer: std::io::Result<T>) -> Result<T> {
    crate::style::after_prompt();
    match answer {
        Ok(answer) => Ok(answer),
        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => Err(Cancelled.into()),
        Err(error) => Err(error.into()),
    }
}

pub fn confirm(question: &str, default: bool) -> Result<bool> {
    crate::style::before_prompt();
    answered(cliclack::confirm(question).initial_value(default).interact())
}

/// Pick one of `options`, each a value, a label, and a hint shown beside it.
pub fn select<T: Clone + Eq>(question: &str, options: &[(T, &str, &str)], default: T) -> Result<T> {
    crate::style::before_prompt();
    let mut select = cliclack::select(question).initial_value(default);
    for (value, label, hint) in options {
        select = select.item(value.clone(), *label, *hint);
    }
    answered(select.interact())
}

/// Pick any of `options`, each a value and a label, starting with `defaults` picked. Picking none is
/// an answer too.
pub fn multiselect<T: Clone + Eq>(question: &str, options: &[(T, &str)], defaults: &[T]) -> Result<Vec<T>> {
    crate::style::before_prompt();
    let mut select = cliclack::multiselect(question)
        .initial_values(defaults.to_vec())
        .required(false);
    for (value, label) in options {
        select = select.item(value.clone(), *label, "");
    }
    answered(select.interact())
}

pub fn text(
    question: &str,
    placeholder: &str,
    validate: impl Fn(&String) -> Result<(), String> + 'static,
) -> Result<String> {
    crate::style::before_prompt();
    answered(
        cliclack::input(question)
            .placeholder(placeholder)
            .validate(move |value: &String| validate(value))
            .interact(),
    )
}
