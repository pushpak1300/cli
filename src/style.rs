//! Terminal output in Baton's style (laravel/baton), so the Laravel CLIs read alike: one timeline
//! down the left edge, with every message, prompt, and step hung off it.

use std::fmt::Display;
use std::io::IsTerminal;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::builder::styling::{AnsiColor, Color, Style, Styles};

mod banner;

/// A color in console output. Baton keeps to the 16 ANSI colors, so the reader's own terminal
/// theme decides the shades.
#[derive(Clone, Copy)]
pub enum Tone {
    /// cyan, for the active prompt, spinners, and names in backticks.
    Accent,
    /// green, for success.
    Success,
    /// yellow, for warnings and invalid prompt input.
    Warning,
    /// red, for errors.
    Error,
    /// gray, for the rail and box borders.
    Rail,
    /// dim, for placeholders, hints, and timings.
    Muted,
}

impl Tone {
    const fn sgr(self) -> &'static str {
        match self {
            Self::Accent => "36",
            Self::Success => "32",
            Self::Warning => "33",
            Self::Error => "31",
            Self::Rail => "90",
            Self::Muted => "2",
        }
    }

    /// `text` in this tone, or unchanged for plain output.
    pub fn paint(self, text: impl Display, colors: Colors) -> String {
        sgr(self.sgr(), text, colors)
    }
}

fn sgr(codes: &str, text: impl Display, colors: Colors) -> String {
    let text = text.to_string();
    if matches!(colors, Colors::Plain) || text.is_empty() {
        return text;
    }
    format!("\x1b[{codes}m{text}\x1b[0m")
}

/// Whether a stream shows colors.
#[derive(Clone, Copy)]
pub enum Colors {
    Plain,
    Ansi,
}

impl Colors {
    fn detect(terminal: bool) -> Self {
        if terminal && color_allowed() {
            Self::Ansi
        } else {
            Self::Plain
        }
    }

    pub fn stdout() -> Self {
        Self::detect(std::io::stdout().is_terminal())
    }

    /// Plain while messages go to the agent log.
    pub fn stderr() -> Self {
        Self::detect(LOG.get().is_none() && std::io::stderr().is_terminal())
    }
}

/// Where messages go while an agent runs the CLI, instead of stderr.
static LOG: std::sync::OnceLock<std::sync::Mutex<std::fs::File>> = std::sync::OnceLock::new();

/// Send messages to `file` instead of stderr, without colors, the timeline, or spinners.
pub fn log_to(file: std::fs::File) {
    let _ = LOG.set(std::sync::Mutex::new(file));
}

/// Whether output draws the timeline: on a terminal, outside agent runs.
fn styled() -> bool {
    LOG.get().is_none() && std::io::stderr().is_terminal() && !dumb()
}

/// Write one line of a message to stderr, or to the agent log.
fn line(text: std::fmt::Arguments) {
    match LOG.get() {
        Some(log) => {
            use std::io::Write;
            let mut log = log.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let _ = writeln!(log, "{text}");
        }
        None => eprintln!("{text}"),
    }
}

fn color_allowed() -> bool {
    std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty()) && !dumb()
}

fn dumb() -> bool {
    std::env::var_os("TERM").is_some_and(|value| value == "dumb")
}

/// Help styles for clap, matching the hand-written CLI help.
pub fn styles() -> Styles {
    let ansi = |color: AnsiColor| Style::new().fg_color(Some(Color::Ansi(color)));
    Styles::styled()
        .header(Style::new().bold())
        .usage(Style::new().bold())
        .literal(ansi(AnsiColor::Cyan))
        .placeholder(Style::new().dimmed())
}

/// `text` in bold, or unchanged for plain output.
pub fn bold(text: &str, colors: Colors) -> String {
    sgr("1", text, colors)
}

// The timeline...

/// Set in a process this one hands over to, such as the CLI rerunning itself after an update, so
/// the new process carries on the timeline instead of opening another.
const CONTINUED: &str = "LARAVEL_CLI_TIMELINE";

static OPENED: AtomicBool = AtomicBool::new(false);
static WROTE_BLOCK: AtomicBool = AtomicBool::new(false);

fn continued() -> bool {
    std::env::var_os(CONTINUED).is_some()
}

/// Let `command` carry on this process's timeline.
pub fn hand_over(command: &mut std::process::Command) {
    if OPENED.load(Ordering::Relaxed) {
        command.env(CONTINUED, "1");
    }
}

/// The `╭` cap, written once by whatever draws first.
fn open() {
    if OPENED.swap(true, Ordering::Relaxed) {
        return;
    }
    // The process that handed over already drew the cap and blocks above.
    if continued() {
        WROTE_BLOCK.store(true, Ordering::Relaxed);
        return;
    }
    // A blank line first, so the cap doesn't sit against the command that was typed.
    eprintln!("\n{}", Tone::Rail.paint("╭", Colors::stderr()));
}

/// Settle the banner, open the timeline if needed, and return the rail line that separates a block
/// from the one before.
fn begin_block() -> String {
    banner::settle();
    separator()
}

/// Open the timeline if needed and return the rail line that separates a block from the one before.
fn separator() -> String {
    open();
    if WROTE_BLOCK.swap(true, Ordering::Relaxed) {
        format!("{}\n", rail())
    } else {
        String::new()
    }
}

/// Close the timeline with its `╰` cap, if anything opened it.
pub fn close() {
    banner::settle();
    show_cursor();
    if OPENED.load(Ordering::Relaxed) {
        eprintln!("{}\n", Tone::Rail.paint("╰", Colors::stderr()));
    }
}

fn rail() -> String {
    Tone::Rail.paint("│", Colors::stderr())
}

/// Write a block to the timeline, below the rail line that separates it from the one before.
fn block(lines: &[String]) {
    let separator = begin_block();
    eprintln!("{separator}{}", lines.join("\n"));
}

/// `content` hung off the rail: `symbol` in the first row, the rail beside the rest.
fn gutter(symbol: &str, content: &[String]) -> Vec<String> {
    let rail = rail();
    content
        .iter()
        .enumerate()
        .map(|(row, text)| {
            let edge = if row == 0 { symbol } else { &rail };
            if text.is_empty() {
                edge.to_owned()
            } else {
                format!("{edge}  {text}")
            }
        })
        .collect()
}

/// The terminal's width, less a column of margin so nothing writes into the last cell.
fn usable() -> usize {
    let columns = console::Term::stderr()
        .size_checked()
        .map_or(80, |(_, columns)| columns as usize);
    columns.saturating_sub(1).max(GUTTER + 1)
}

/// The rail, its glyph, and the two spaces after it.
const GUTTER: usize = 3;

/// Boxes share a width so they keep a rhythm down the timeline.
const BOX_WIDTH: usize = 64;

fn box_width() -> usize {
    BOX_WIDTH.min(usable() - GUTTER)
}

/// The shared measure, widened for a token that can't be broken, but never past the terminal.
fn measure_for(needed: usize) -> usize {
    (usable() - GUTTER).min(BOX_WIDTH.max(needed))
}

fn text_width(text: &str) -> usize {
    console::measure_text_width(text)
}

/// `text` padded with spaces to `columns`.
fn pad(text: &str, columns: usize) -> String {
    format!("{text}{}", " ".repeat(columns.saturating_sub(text_width(text))))
}

/// The words of `text`, keeping a backtick pair whole so a command is never broken across lines.
fn tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut code = false;
    for (index, character) in text.char_indices() {
        match character {
            '`' => code = !code,
            ' ' if !code => {
                if index > start {
                    tokens.push(&text[start..index]);
                }
                start = index + 1;
            }
            _ => {}
        }
    }
    if start < text.len() {
        tokens.push(&text[start..]);
    }
    tokens
}

/// `text` broken on words to `columns`, one entry per line. A blank line stays blank.
fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut current = String::new();
        for token in tokens(paragraph) {
            if !current.is_empty() && text_width(&current) + 1 + text_width(token) > columns {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(token);
        }
        lines.push(current);
    }
    lines
}

/// Backtick pairs in cyan, the one piece of markup the timeline has. Inside colored text a span
/// takes the reader's own foreground instead, since cyan in a green or red line reads as two
/// colors fighting.
fn code_spans(text: &str, tone: Option<Tone>) -> String {
    let colors = Colors::stderr();
    let parts: Vec<&str> = text.split('`').collect();
    // An odd number of backticks leaves the last one unpaired, and it stays plain text.
    let unpaired = parts.len().is_multiple_of(2);
    parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let inside = index % 2 == 1;
            if inside && !(unpaired && index == parts.len() - 1) {
                let span = format!("`{part}`");
                match tone {
                    Some(_) => span,
                    None => Tone::Accent.paint(span, colors),
                }
            } else {
                let part = if inside { format!("`{part}") } else { (*part).to_owned() };
                tone.map_or_else(|| part.clone(), |tone| tone.paint(&part, colors))
            }
        })
        .collect()
}

/// The longest word in `text`, which the measure grows to fit rather than break.
fn longest_token(text: &str) -> usize {
    text.lines().flat_map(tokens).map(text_width).max().unwrap_or_default()
}

/// The block that opens a command: the animated banner, or without interaction or in a terminal
/// too small for it, `title` in a cyan block joined to the rail by `▐`.
pub fn intro(title: &str, interactive: bool) {
    if !styled() || continued() {
        return;
    }
    if interactive && banner::play() {
        return;
    }
    let colors = Colors::stderr();
    block(&[format!(
        "{}{}",
        Tone::Accent.paint("▐", colors),
        sgr("1;30;46", format!("  {title} "), colors)
    )]);
}

/// Print an informational message on stderr.
pub fn info(message: impl Display) {
    let message = message.to_string();
    if !styled() {
        line(format_args!("{message}"));
        return;
    }
    block(&gutter(
        &Tone::Accent.paint("●", Colors::stderr()),
        &note_lines(None, &message),
    ));
}

/// Print a success message on stderr.
pub fn success(message: impl Display) {
    note(Tone::Success, "✔", message);
}

/// Print a warning on stderr.
pub fn warn(message: impl Display) {
    note(Tone::Warning, "▲", message);
}

/// Print an error message on stderr.
pub fn error(message: impl Display) {
    note(Tone::Error, "✘", message);
}

/// A glyph in the rail and the message beside it. Redirected output and `TERM=dumb` are plain text.
fn note(tone: Tone, symbol: &str, message: impl Display) {
    let message = message.to_string();
    if !styled() {
        line(format_args!("{message}"));
        return;
    }
    block(&gutter(
        &tone.paint(symbol, Colors::stderr()),
        &note_lines(Some(tone), &message),
    ));
}

/// The note's first line wrapped to the shared measure, then any detail lines verbatim, since
/// output such as a compiler's diagnostics is laid out with spaces.
fn note_lines(tone: Option<Tone>, message: &str) -> Vec<String> {
    let (first, details) = message.split_once('\n').unwrap_or((message, ""));
    let mut lines: Vec<String> = wrap(first, measure_for(longest_token(first)))
        .iter()
        .map(|line| code_spans(line, tone))
        .collect();
    lines.extend(details.lines().map(str::to_owned));
    lines
}

/// How long something took, as `12.3ms` or `1.25s`, matching the framework's durations.
pub fn elapsed(duration: std::time::Duration) -> String {
    if duration < std::time::Duration::from_secs(1) {
        format!("{:.1}ms", duration.as_secs_f64() * 1000.0)
    } else {
        format!("{:.2}s", duration.as_secs_f64())
    }
}

/// A box hung off the rail, with `title` in its top border and `footer` in its bottom one. The rail
/// is the box's left edge, joined to its bottom border by `├──`.
fn titled_box(
    symbol: &str,
    title: &str,
    title_tone: Option<Tone>,
    content: &[String],
    footer: &str,
    width: usize,
) -> Vec<String> {
    let colors = Colors::stderr();
    let border = |text: &str| Tone::Rail.paint(text, colors);
    let title = match title_tone {
        Some(tone) => code_spans(title, Some(tone)),
        None => sgr("2", title, colors),
    };
    let top = format!("{symbol}  {title} ");
    let top_rule = (GUTTER + width).saturating_sub(text_width(&top) + 1);
    let mut lines = vec![format!("{top}{}", border(&format!("{}╮", "─".repeat(top_rule))))];
    for text in content {
        lines.push(format!("{}  {}{}", rail(), pad(text, width - 1), border("│")));
    }
    let tail = if footer.is_empty() {
        "╯".to_owned()
    } else {
        format!(" {footer} ╯")
    };
    let bottom_rule = width.saturating_sub(text_width(&tail));
    lines.push(border(&format!("├──{}{tail}", "─".repeat(bottom_rule))));
    lines
}

/// A boxed callout on the timeline, for the installer's closing message. Redirected output and
/// `TERM=dumb` print the label and lines without the box.
pub fn callout(label: &str, lines: &[String]) {
    if !styled() {
        line(format_args!("{label}\n"));
        for text in lines {
            line(format_args!("{text}"));
        }
        return;
    }
    let needed = lines.iter().map(|line| text_width(line)).max().unwrap_or_default();
    // The right border, and a column of air before it.
    let width = measure_for(needed + 2);
    block(&titled_box(
        &Tone::Success.paint("✔", Colors::stderr()),
        label,
        Some(Tone::Success),
        lines,
        "",
        width,
    ));
}

static CURSOR_HIDDEN: AtomicBool = AtomicBool::new(false);

/// Hide the cursor while a spinner draws. Ctrl+C or a termination signal would otherwise end the
/// process with the cursor still hidden, leaving the shell without one, so they restore it first.
fn hide_cursor() {
    static RESTORE_ON_SIGNAL: std::sync::Once = std::sync::Once::new();
    RESTORE_ON_SIGNAL.call_once(|| {
        let _ = ctrlc::set_handler(|| {
            banner::restore_keys();
            show_cursor();
            eprintln!();
            std::process::exit(130);
        });
    });
    if !CURSOR_HIDDEN.swap(true, Ordering::Relaxed) {
        let _ = console::Term::stderr().hide_cursor();
    }
}

fn show_cursor() {
    if CURSOR_HIDDEN.swap(false, Ordering::Relaxed) {
        let _ = console::Term::stderr().show_cursor();
    }
}

/// A blank row under a spinner, so it never sits against the bottom of the window. Prompts get one
/// from the newline that ends their frame. The space keeps indicatif from dropping an empty last line.
const SPINNER_BUFFER: &str = "\n ";

/// A titled box of labeled values, like the summary of what a step set up, with `footer` in its
/// bottom border. Long values wrap beside their label. Redirected output prints the label and rows
/// without the box.
pub fn summary(label: &str, rows: &[(&str, String)], footer: &str) {
    let key_width = rows.iter().map(|(key, _)| text_width(key)).max().unwrap_or_default() + 3;
    if !styled() {
        line(format_args!("{label}"));
        for (key, value) in rows {
            line(format_args!("{}{value}", pad(key, key_width)));
        }
        return;
    }
    let width = box_width();
    // The box's padding and right border, and a column of air before it.
    let value_width = width.saturating_sub(key_width + 2).max(1);
    let colors = Colors::stderr();
    let lines: Vec<String> = rows
        .iter()
        .flat_map(|(key, value)| {
            wrap(value, value_width)
                .into_iter()
                .enumerate()
                .map(move |(index, text)| {
                    let key = if index == 0 { *key } else { "" };
                    format!("{}{text}", pad(&Tone::Muted.paint(key, colors), key_width))
                })
        })
        .collect();
    block(&titled_box(
        &Tone::Success.paint("✔", colors),
        label,
        Some(Tone::Success),
        &lines,
        footer,
        width,
    ));
}

/// Run one step of work behind a spinner, then replace the spinner with `✔ done` and how long it
/// took. Redirected output prints only the finished line. A failed step leaves no line, so its error
/// reads on its own.
pub fn task<T>(running: &str, done: &str, work: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    let started = std::time::Instant::now();
    let colors = Colors::stderr();
    let spinner = styled().then(|| {
        let first = !OPENED.load(Ordering::Relaxed) || !WROTE_BLOCK.load(Ordering::Relaxed);
        let separator = begin_block();
        let spinner = cliclack::spinner().with_template(&format!(
            "{separator}{{spinner{}}}  {{msg}}{SPINNER_BUFFER}",
            if matches!(colors, Colors::Plain) { "" } else { ":.cyan" }
        ));
        hide_cursor();
        spinner.start(code_spans(running, None));
        (spinner, separator, first)
    });
    let result = work();
    let line = format!(
        "{}  {}",
        code_spans(done, Some(Tone::Success)),
        Tone::Muted.paint(elapsed(started.elapsed()), colors)
    );
    show_cursor();
    match (&result, spinner) {
        (Ok(_), Some((spinner, separator, _))) => {
            spinner.stop(format!("{separator}{}  {line}", Tone::Success.paint("✔", colors)));
        }
        (Err(_), Some((spinner, _, first))) => {
            spinner.clear();
            // The error that follows takes the place this step would have had.
            if first {
                WROTE_BLOCK.store(false, Ordering::Relaxed);
            }
        }
        (Ok(_), None) => success(line),
        (Err(_), None) => {}
    }
    result
}

/// A spinner beside `message` for work that leaves nothing behind, off the timeline. It disappears
/// when dropped.
pub fn transient_spinner(message: &str) -> TransientSpinner {
    banner::settle();
    let spinner = cliclack::spinner().with_template(&format!(
        "{{spinner{}}}  {{msg}}{SPINNER_BUFFER}",
        if matches!(Colors::stderr(), Colors::Plain) {
            ""
        } else {
            ":.cyan"
        }
    ));
    hide_cursor();
    spinner.start(message);
    TransientSpinner(spinner)
}

pub struct TransientSpinner(cliclack::ProgressBar);

impl Drop for TransientSpinner {
    fn drop(&mut self) {
        self.0.clear();
        show_cursor();
    }
}

// Prompts...

/// Set while a prompt draws the rail line above itself, the way every other block does.
static PROMPT_SEPARATED: AtomicBool = AtomicBool::new(false);

/// Get the timeline ready for a prompt.
pub fn before_prompt() {
    PROMPT_SEPARATED.store(!separator().is_empty(), Ordering::Relaxed);
}

/// Snap the banner, still playing behind the first prompt, to its end once that's answered.
pub fn after_prompt() {
    banner::settle();
}

/// Baton's prompt: the label in the top border of a box hung off the rail, the answer inside, and
/// the hint or error beneath. `◆` waits on an answer, `✔` has one, `▲` holds invalid input, and
/// `✘` was cancelled.
struct Theme;

pub fn install_theme() {
    cliclack::set_theme(Theme);
}

fn plain() -> console::Style {
    console::Style::new().force_styling(!matches!(Colors::stderr(), Colors::Plain))
}

/// One row inside the prompt's box.
fn row(text: &str) -> String {
    format!(
        "{}  {}{}\n",
        rail(),
        pad(text, box_width() - 1),
        Tone::Rail.paint("│", Colors::stderr())
    )
}

impl cliclack::Theme for Theme {
    fn state_symbol(&self, state: &cliclack::ThemeState) -> String {
        use cliclack::ThemeState;

        let colors = Colors::stderr();
        match state {
            ThemeState::Active => Tone::Accent.paint("◆", colors),
            ThemeState::Submit => Tone::Success.paint("✔", colors),
            ThemeState::Error(_) => Tone::Warning.paint("▲", colors),
            ThemeState::Cancel => Tone::Error.paint("✘", colors),
        }
    }

    fn spinner_chars(&self) -> String {
        "⠂⠒⠐⠰⠠⠤⠄⠆ ".to_owned()
    }

    fn format_progress_start(&self, template: &str, _grouped: bool, _last: bool) -> String {
        template.to_owned()
    }

    fn format_progress_message(&self, text: &str) -> String {
        text.to_owned()
    }

    fn format_progress_with_state(
        &self,
        message: &str,
        _grouped: bool,
        _last: bool,
        _state: &cliclack::ThemeState,
    ) -> String {
        message.to_owned()
    }

    fn format_header(&self, state: &cliclack::ThemeState, prompt: &str) -> String {
        use cliclack::ThemeState;

        let separator = if PROMPT_SEPARATED.load(Ordering::Relaxed) {
            format!("{}\n", rail())
        } else {
            String::new()
        };
        let tone = match state {
            ThemeState::Error(_) => Some(Tone::Warning),
            ThemeState::Cancel => Some(Tone::Error),
            _ => None,
        };
        let top = titled_box(&self.state_symbol(state), prompt, tone, &[], "", box_width());
        format!("{separator}{}\n", top[0])
    }

    fn format_footer_with_message(&self, state: &cliclack::ThemeState, _message: &str) -> String {
        use cliclack::ThemeState;

        let colors = Colors::stderr();
        let bottom = titled_box("", "", None, &[], "", box_width()).pop().unwrap_or_default();
        match state {
            ThemeState::Error(error) if !error.is_empty() => {
                format!("{bottom}\n{}  {}\n", rail(), Tone::Warning.paint(error, colors))
            }
            ThemeState::Cancel => format!("{bottom}\n{}  {}\n", rail(), Tone::Error.paint("Canceled.", colors)),
            _ => format!("{bottom}\n"),
        }
    }

    fn input_style(&self, state: &cliclack::ThemeState) -> console::Style {
        match state {
            cliclack::ThemeState::Cancel => plain().dim().strikethrough(),
            _ => plain(),
        }
    }

    fn placeholder_style(&self, _state: &cliclack::ThemeState) -> console::Style {
        plain().dim()
    }

    fn cursor_with_style(&self, cursor: &cliclack::StringCursor, style: &console::Style) -> String {
        let (left, cursor, right) = cursor.split();
        format!(
            "{}{}{}",
            style.apply_to(left),
            plain().reverse().apply_to(cursor),
            style.apply_to(right)
        )
    }

    fn format_input(&self, state: &cliclack::ThemeState, cursor: &cliclack::StringCursor) -> String {
        let style = self.input_style(state);
        match state {
            cliclack::ThemeState::Active | cliclack::ThemeState::Error(_) => {
                row(&self.cursor_with_style(cursor, &style))
            }
            _ => row(&style.apply_to(cursor.to_string()).to_string()),
        }
    }

    fn format_placeholder(&self, state: &cliclack::ThemeState, cursor: &cliclack::StringCursor) -> String {
        let style = self.placeholder_style(state);
        match state {
            cliclack::ThemeState::Active | cliclack::ThemeState::Error(_) => {
                row(&self.cursor_with_style(cursor, &style))
            }
            _ => row(""),
        }
    }

    fn format_confirm(&self, state: &cliclack::ThemeState, confirm: bool) -> String {
        use cliclack::ThemeState;

        let colors = Colors::stderr();
        let dot = Tone::Accent.paint("● ", colors);
        match state {
            ThemeState::Active | ThemeState::Error(_) if confirm => {
                row(&format!("{dot}Yes{}", Tone::Muted.paint(" / ○ No", colors)))
            }
            ThemeState::Active | ThemeState::Error(_) => {
                row(&format!("{}{dot}No", Tone::Muted.paint("○ Yes / ", colors)))
            }
            ThemeState::Submit => row(if confirm { "Yes" } else { "No" }),
            ThemeState::Cancel => row(&self
                .input_style(state)
                .apply_to(if confirm { "Yes" } else { "No" })
                .to_string()),
        }
    }

    /// The highlighted option's hint sits at the right of its row.
    fn format_select_item(&self, state: &cliclack::ThemeState, selected: bool, label: &str, hint: &str) -> String {
        use cliclack::ThemeState;

        let colors = Colors::stderr();
        match state {
            ThemeState::Submit | ThemeState::Cancel if !selected => String::new(),
            ThemeState::Submit => row(label),
            ThemeState::Cancel => row(&self.input_style(state).apply_to(label).to_string()),
            _ if selected => {
                let option = format!("{}{label}", Tone::Accent.paint("› ● ", colors));
                let room = (box_width() - 1).saturating_sub(text_width(&option) + 2);
                let hint = if hint.is_empty() || text_width(hint) > room {
                    String::new()
                } else {
                    format!(
                        "{}{}",
                        " ".repeat(room - text_width(hint)),
                        Tone::Muted.paint(hint, colors)
                    )
                };
                row(&format!("{option}{hint}"))
            }
            _ => row(&Tone::Muted.paint(format!("  ○ {label}"), colors)),
        }
    }

    /// Like a select's options, with a box beside each that's filled once it's picked. The answer
    /// keeps the picked options, one per row.
    fn format_multiselect_item(
        &self,
        state: &cliclack::ThemeState,
        selected: bool,
        active: bool,
        label: &str,
        _hint: &str,
    ) -> String {
        use cliclack::ThemeState;

        let colors = Colors::stderr();
        match state {
            ThemeState::Submit | ThemeState::Cancel if !selected => String::new(),
            ThemeState::Submit => row(label),
            ThemeState::Cancel => row(&self.input_style(state).apply_to(label).to_string()),
            _ => {
                let pointer = if active { "› " } else { "  " };
                let checkbox = if selected { "◼ " } else { "◻ " };
                let text = format!("{pointer}{checkbox}{label}");
                row(&match (active, selected) {
                    (true, _) => Tone::Accent.paint(text, colors),
                    (false, true) => text,
                    (false, false) => Tone::Muted.paint(text, colors),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_keep_backtick_spans_whole() {
        assert_eq!(
            tokens("run `php artisan boost:install` later"),
            ["run", "`php artisan boost:install`", "later"]
        );
    }

    #[test]
    fn wrap_breaks_on_words_and_never_inside_a_span() {
        assert_eq!(
            wrap("one two `three four` five", 12),
            ["one two", "`three four`", "five"]
        );
        assert_eq!(wrap("first\n\nthird", 64), ["first", "", "third"]);
    }

    #[test]
    fn code_spans_leave_an_unpaired_backtick_as_text() {
        // Tests don't run on a terminal, so nothing is colored.
        assert_eq!(code_spans("a `b` c", None), "a `b` c");
        assert_eq!(code_spans("a `b", None), "a `b");
        assert_eq!(code_spans("`a` `b", Some(Tone::Error)), "`a` `b");
    }

    #[test]
    fn notes_keep_the_layout_of_detail_lines() {
        let diagnostic = [
            "error[E0308]: mismatched types",
            " --> src/main.rs:8:22",
            "  |",
            "8 |     let total: u32 = \"not a number\";",
            "  |                ---   ^^^^^^^^^^^^^^ expected `u32`, found `&str`",
            "  |                |",
            "  |                expected due to this",
            "",
            "For more information about this error, try `rustc --explain E0308`.",
        ];
        let message = format!("couldn't compile `/tmp/example-app`\n{}", diagnostic.join("\n"));

        let mut expected = vec!["couldn't compile `/tmp/example-app`".to_owned()];
        expected.extend(diagnostic.map(str::to_owned));
        assert_eq!(note_lines(Some(Tone::Error), &message), expected);
    }
}
