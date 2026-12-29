//! `xsht guide`: the agent guide and porting guides of the binary that prints
//! them.
//!
//! `make docs` generates every page. Topics are the agent guide's own
//! sections, so that page is the only place that names them.

const PAGE: &str = include_str!("../../../docs/agent-context.md");
const PYTHON: &str = include_str!("../../../docs/python-porting-guide.md");
const PYTHON_CASES: &str = include_str!("../../../docs/python-porting-cases.md");
const SHELL: &str = include_str!("../../../docs/shell-porting-guide.md");
const TYPESCRIPT: &str = include_str!("../../../docs/typescript-porting-guide.md");

struct Topic {
    name: String,
    title: &'static str,
    text: &'static str,
}

/// A page without the line that says how it was generated.
fn body(page: &'static str) -> &'static str {
    let (_, body) = page.split_once("-->").expect("the page has a generated header");
    body.trim()
}

fn porting(name: &str, page: &'static str) -> Topic {
    let text = body(page);
    let title = text.lines().next().and_then(|line| line.strip_prefix("# "));
    Topic { name: name.to_string(), title: title.expect("the page starts with its title"), text }
}

/// The guide's sections, each named by the first word of its heading in
/// lowercase.
fn sections() -> Vec<Topic> {
    let page = body(PAGE);
    let mut starts = Vec::new();
    let mut offset = 0;
    let mut fenced = false;
    for line in page.split_inclusive('\n') {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced && let Some(title) = line.strip_prefix("## ") {
            starts.push((offset, title.trim_end()));
        }
        offset += line.len();
    }
    let ends = starts.iter().skip(1).map(|(start, _)| *start).chain([page.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|((start, title), end)| Topic {
            name: title
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect::<String>()
                .to_ascii_lowercase(),
            title,
            text: page[*start..end].trim_end(),
        })
        .collect()
}

fn topics() -> Vec<Topic> {
    let mut topics = sections();
    topics.push(porting("shell", SHELL));
    topics.push(porting("python", PYTHON));
    topics.push(porting("python-cases", PYTHON_CASES));
    topics.push(porting("typescript", TYPESCRIPT));
    topics
}

pub(crate) fn list() -> String {
    let topics = topics();
    let width = topics.iter().map(|topic| topic.name.len()).max().unwrap_or(0);
    topics
        .iter()
        .map(|topic| format!("{:<width$}  {}\n", topic.name, topic.title))
        .collect()
}

/// The agent guide, or the named topics in the order given.
pub(crate) fn guide(names: &[String]) -> Result<String, String> {
    if names.is_empty() {
        return Ok(format!("{}\n", body(PAGE)));
    }
    let topics = topics();
    let mut texts = Vec::new();
    for name in names {
        let topic = topics.iter().find(|topic| topic.name == *name).ok_or_else(|| {
            let known = topics.iter().map(|topic| topic.name.as_str()).collect::<Vec<_>>();
            format!("the guide has no topic `{name}`; topics: {}", known.join(", "))
        })?;
        texts.push(topic.text);
    }
    Ok(format!("{}\n", texts.join("\n\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn topics_have_distinct_names_and_cover_the_guide() {
        let topics = topics();
        let names = topics.iter().map(|topic| topic.name.as_str()).collect::<BTreeSet<_>>();
        assert_eq!(names.len(), topics.len(), "{names:?}");
        assert!(!names.contains(""), "{names:?}");
        let page = body(PAGE);
        let first = page.find("\n## ").expect("the guide has sections") + 1;
        let texts = sections().iter().map(|topic| topic.text).collect::<Vec<_>>();
        assert_eq!(&page[first..], texts.join("\n\n"));
    }
}
