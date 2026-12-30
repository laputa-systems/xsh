use crate::xsht::commands::{COMMANDS, CommandSpec, HelpSection, OptionSpec, TOPICS, find, find_topic};
use std::fmt::Write as _;

pub(crate) fn root_help() -> String {
    let mut help = String::new();
    writeln!(help, "{}", xsh::version::version_line("xsht", env!("CARGO_PKG_VERSION"))).expect("write help heading");
    help.push_str(
        r#"
Usage:
  xsht <COMMAND> [OPTIONS]
  xsht -h | --help
  xsht -V | --version
  xsht --startup
  xsht --build-info
  xsht <COMMAND> -h | --help
  xsht help [COMMAND|TOPIC]

Common options:
  -h, --help     Show help
  -V, --version  Print the version and source revision and exit
  --build-info   Print the version, source revision and C library identity and exit
  --startup      Start and exit without running a command

Start here:
"#,
    );

    for command in COMMANDS {
        writeln!(
            help,
            "  {:<18} xsht {} {}",
            command.quick_label, command.name, command.args
        )
        .expect("write help quick start");
    }

    help.push_str("\nCommand reference:\n\n");
    for (index, command) in COMMANDS.iter().enumerate() {
        render_command(&mut help, command, false);
        if index + 1 < COMMANDS.len() {
            help.push('\n');
        }
    }

    help.push_str(
        r#"
Common workflows:

  xsht check .
  xsht lint --fix .
  xsht test --cov
"#,
    );
    help.push_str("\nHelp topics:\n");
    let width = TOPICS.iter().map(|topic| topic.name.len()).max().unwrap_or(0);
    for topic in TOPICS {
        writeln!(help, "  xsht help {:<width$}  {}", topic.name, topic.summary)
            .expect("write help topic");
    }
    help.push('\n');
    help.push_str(include_str!("../../../src/entrypoints/owned-help.txt"));
    help
}

pub(crate) fn command_help(name: &str) -> Option<String> {
    let command = find(name)?;
    let mut help = String::new();
    render_command(&mut help, command, true);
    help.push_str("\n  -h, --help  Show help\n");
    help.push_str(TRAILER);
    Some(help)
}

/// Ends every command and topic help. It names `xsht --help`, which lists
/// every command and topic.
const TRAILER: &str = "\nSee `xsht --help` for every command and help topic.\n";

/// The help of a topic that is not a command, such as `config`.
pub(crate) fn topic_help(name: &str) -> Option<String> {
    let topic = find_topic(name)?;
    let mut help = String::new();
    writeln!(help, "xsht help {} — {}", topic.name, topic.summary).expect("write topic heading");
    render_sections(&mut help, topic.sections);
    help.push_str(TRAILER);
    Some(help)
}

fn render_command(help: &mut String, command: &CommandSpec, standalone: bool) {
    if standalone {
        writeln!(
            help,
            "xsht {} — {}\n\nUsage:",
            command.name, command.summary
        )
        .expect("write help command heading");
    } else {
        writeln!(help, "{} — {}", command.name, command.summary)
            .expect("write help command heading");
    }

    for usage in command.usage_lines() {
        writeln!(help, "  {usage}").expect("write help usage");
    }

    if !command.notes.is_empty() {
        help.push('\n');
        for note in command.notes {
            writeln!(help, "  {note}").expect("write help note");
        }
    }

    if !command.options.is_empty() {
        help.push('\n');
        render_options(help, command.options);
    }

    if standalone {
        render_sections(help, command.details);
    }

    if !command.examples.is_empty() {
        help.push_str("\n  Examples:\n");
        for example in command.examples {
            writeln!(help, "    {example}").expect("write help example");
        }
    }
}

fn render_options(help: &mut String, options: &[OptionSpec]) {
    let syntaxes: Vec<String> = options.iter().map(OptionSpec::syntax).collect();
    let width = syntaxes.iter().map(String::len).max().unwrap_or(0);
    for (option, syntax) in options.iter().zip(&syntaxes) {
        writeln!(help, "  {syntax:width$}  {}", option.description).expect("write help option");
    }
}

/// The widest line of long help.
const HELP_WIDTH: usize = 80;

/// Renders each section as an indented title and its wrapped paragraphs.
/// Text is indented by four spaces, so no line of it reads as an option row.
pub(crate) fn render_sections(help: &mut String, sections: &[HelpSection]) {
    for section in sections {
        writeln!(help, "\n  {}:", section.title).expect("write help section title");
        let mut first = true;
        for paragraph in section.text.split("\n\n").filter(|text| !text.trim().is_empty()) {
            if !first {
                help.push('\n');
            }
            first = false;
            let mut blocks: Vec<String> = Vec::new();
            for line in paragraph.lines().map(str::trim) {
                if line.starts_with("- ") || blocks.is_empty() {
                    blocks.push(line.to_string());
                } else if let Some(block) = blocks.last_mut() {
                    block.push(' ');
                    block.push_str(line);
                }
            }
            for block in blocks.iter().filter(|block| !block.is_empty()) {
                match block.strip_prefix("- ") {
                    Some(item) => wrap(help, item, "    - ", "      "),
                    None => wrap(help, block, "    ", "    "),
                }
            }
        }
    }
}

/// Fills lines up to `HELP_WIDTH`, breaking only at spaces outside backticks,
/// so a code span stays on one line.
fn wrap(help: &mut String, text: &str, first_indent: &str, indent: &str) {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_code = false;
    for character in text.chars() {
        if character == '`' {
            in_code = !in_code;
        }
        if character.is_whitespace() {
            if in_code {
                if !word.ends_with(' ') {
                    word.push(' ');
                }
            } else if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(character);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    let mut line = first_indent.to_string();
    let mut empty = true;
    for word in words {
        if !empty && line.chars().count() + 1 + word.chars().count() > HELP_WIDTH {
            writeln!(help, "{line}").expect("write help line");
            line = indent.to_string();
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line.push_str(&word);
        empty = false;
    }
    writeln!(help, "{line}").expect("write help line");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xsht::commands::HelpTopic;

    fn normalized(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn pages() -> Vec<(&'static str, &'static [HelpSection], String)> {
        let commands = COMMANDS.iter().map(|command| {
            (command.name, command.details, command_help(command.name).expect("command help"))
        });
        let topics = TOPICS.iter().map(|topic: &HelpTopic| {
            (topic.name, topic.sections, topic_help(topic.name).expect("topic help"))
        });
        commands.chain(topics).collect()
    }

    #[test]
    fn every_help_section_renders_only_in_its_own_help() {
        let root = normalized(&root_help());
        for (name, sections, help) in pages() {
            assert!(help.contains("xsht --help"), "`{name}` help does not name `xsht --help`");
            let page = normalized(&help);
            for section in sections {
                assert!(help.contains(&format!("\n  {}:\n", section.title)), "`{name}` lacks {}", section.title);
                let text = normalized(section.text);
                assert!(page.contains(&text), "`{name}` help drops text of {}", section.title);
                assert!(!root.contains(&text), "root help repeats {} of `{name}`", section.title);
                assert!(!text.contains("--force-frames"));
            }
            let mut rendered = String::new();
            render_sections(&mut rendered, sections);
            for line in rendered.lines() {
                assert!(line.chars().count() <= HELP_WIDTH, "`{name}` help line is too wide: {line}");
                assert!(line.is_empty() || line.starts_with("    ") || line.starts_with("  ") && line.ends_with(':'),
                    "`{name}` help line is not indented: {line}");
                assert!(!line.starts_with("  -"), "`{name}` help line reads as an option: {line}");
            }
        }
    }

    /// Every `lint.NAME` that long help mentions is a diagnostic code, so a
    /// renamed or removed rule cannot linger in help.
    #[test]
    fn every_lint_code_named_in_help_exists() {
        let mut named = 0;
        for (page, sections, _) in pages() {
            for section in sections {
                for (start, _) in section.text.match_indices("lint.") {
                    let preceded = section.text[..start].chars().next_back();
                    if preceded.is_some_and(|character| character.is_alphanumeric() || character == '-') {
                        continue;
                    }
                    let code = section.text[start..]
                        .split(|character: char| !(character.is_ascii_lowercase() || character == '-' || character == '.'))
                        .next()
                        .unwrap_or_default()
                        .trim_end_matches('.');
                    if code == "lint" {
                        continue;
                    }
                    named += 1;
                    assert!(
                        xsh::diagnostic::DiagnosticCode::from_name(code).is_some(),
                        "`xsht help {page}` names {code}, which is not a diagnostic code"
                    );
                }
            }
        }
        assert!(named >= 8, "help names {named} lint codes");
    }

    #[test]
    fn topics_are_listed_and_never_shadow_a_command() {
        let root = root_help();
        assert!(root.contains("xsht help [COMMAND|TOPIC]"));
        for topic in TOPICS {
            assert!(find(topic.name).is_none(), "topic `{}` is also a command", topic.name);
            assert!(root.contains(&format!("xsht help {}", topic.name)), "root help omits topic `{}`", topic.name);
            assert!(!topic.sections.is_empty());
        }
        assert!(topic_help("check").is_none());
        assert!(topic_help("nope").is_none());
    }

    #[test]
    fn wrapping_keeps_code_spans_and_list_items_whole() {
        let mut help = String::new();
        render_sections(&mut help, &[HelpSection {
            title: "T",
            text: "one `two three` four\n\n- item that\ncontinues\n- next\n",
        }]);
        assert_eq!(help, "\n  T:\n    one `two three` four\n\n    - item that continues\n    - next\n");
        let mut long = String::new();
        wrap(&mut long, &"word ".repeat(40), "    - ", "      ");
        let lines = long.lines().collect::<Vec<_>>();
        assert!(lines.len() > 1 && lines[0].starts_with("    - word") && lines[1].starts_with("      word"));
        assert!(lines.iter().all(|line| line.len() <= HELP_WIDTH));
    }
}
