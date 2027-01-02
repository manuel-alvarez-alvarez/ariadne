//! A change of skill names in the text of a workflow document.

use super::text_form::flow_list;
use super::yaml::{self, Node, Value};

/// `document` with each skill that it names brought to the name that `rename`
/// gives it, or `None` where no name moves. A name that a list has already is
/// dropped. A list that changes is written as `[a, b]`, and each other
/// character stays. A text that is no YAML names no skill.
pub fn rename_skills(document: &str, rename: impl Fn(&str) -> String) -> Option<String> {
    let root = yaml::read(document).ok()?;
    let mut lists = Vec::new();
    skill_lists(&root, &mut lists);
    let characters: Vec<char> = document.chars().collect();
    let mut renamed = String::new();
    let mut copied = 0;
    for list in lists {
        if list.names.iter().all(|name| rename(name) == *name) {
            continue;
        }
        let mut names: Vec<String> = Vec::new();
        for name in list.names {
            let name = rename(name);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        renamed.extend(&characters[copied..list.start]);
        renamed.push_str(&format!("skills: {}", flow_list(&names)));
        copied = list.end;
    }
    (copied > 0).then(|| {
        renamed.extend(&characters[copied..]);
        renamed
    })
}

/// One `skills` key: where it starts, where its list ends, and the names.
struct SkillList<'a> {
    start: usize,
    end: usize,
    names: Vec<&'a str>,
}

fn skill_lists<'a>(node: &'a Node, lists: &mut Vec<SkillList<'a>>) {
    match &node.value {
        Value::Text(_) => {}
        Value::List(items) => items.iter().for_each(|item| skill_lists(item, lists)),
        Value::Map(entries) => {
            for entry in entries {
                match &entry.value.value {
                    Value::List(items) if entry.key == "skills" => lists.push(SkillList {
                        start: entry.start,
                        end: entry.value.end,
                        names: items
                            .iter()
                            .filter_map(|item| match &item.value {
                                Value::Text(name) => Some(name.as_str()),
                                _ => None,
                            })
                            .collect(),
                    }),
                    _ => skill_lists(&entry.value, lists),
                }
            }
        }
    }
}
