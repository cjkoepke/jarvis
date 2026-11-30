use crate::standards::Standards;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::fs;

pub const ORCHESTRATION_SKILL: &str = "orchestration";
const MARKDOWN_EMPHASIS: [char; 3] = ['*', '_', '`'];

/// One way of running agents the orchestration skill offers the owner, written there as a
/// sub-item such as `Economy: Cap at 25 agents, third-tier models, xhigh effort.`
pub struct Tier {
    pub name: String,
    pub line: String,
}

impl Tier {
    /// An option offers the tier when its label starts with the tier's name, as
    /// `Balanced (Recommended)` does.
    pub fn starts_label(&self, label: &str) -> bool {
        self.rest_after_name(&label.trim().to_lowercase()).is_some()
    }

    /// What the owner wrote picks the tier when it opens with the tier's name and does not go on
    /// with another word on that line, or when it calls the name a tier anywhere. Case is ignored.
    pub fn is_picked_by(&self, words: &str) -> bool {
        let words = words.trim().to_lowercase();
        let first_line = words.lines().next().unwrap_or_default();
        let opens_with_the_name = self
            .rest_after_name(first_line)
            .is_some_and(|rest| !rest.contains(char::is_alphanumeric));
        opens_with_the_name || contains_word(&words, &format!("{} tier", self.name.to_lowercase()))
    }

    fn rest_after_name<'a>(&self, lowercase_text: &'a str) -> Option<&'a str> {
        lowercase_text
            .strip_prefix(&self.name.to_lowercase())
            .filter(|rest| is_word_edge(rest.chars().next()))
    }
}

pub fn offered(standards: &Standards) -> Vec<Tier> {
    standards
        .skills
        .iter()
        .find(|skill| skill.name == ORCHESTRATION_SKILL)
        .and_then(|skill| fs::read_to_string(skill.file()).ok())
        .map(|text| parse(&text))
        .unwrap_or_default()
}

/// The tiers are the sub-items of the first list item whose sub-items are all written as
/// `Name: what it means`. Naming the list item would tie the gate to the skill's wording, and
/// reading every sub-item of the skill would make a tier of any that holds a colon.
fn parse(skill: &str) -> Vec<Tier> {
    let mut children: Vec<Vec<Option<Tier>>> = Vec::new();
    let mut ancestors: Vec<usize> = Vec::new();
    let markdown = Parser::new_ext(skill, Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
    for (event, range) in markdown.into_offset_iter() {
        match event {
            Event::Start(Tag::Item) => {
                if let Some(&parent) = ancestors.last() {
                    let first_line = skill[range].lines().next().unwrap_or_default().trim_start();
                    let tier = first_line.split_once(char::is_whitespace).and_then(|(_, item)| tier_in(item));
                    children[parent].push(tier);
                }
                ancestors.push(children.len());
                children.push(Vec::new());
            }
            Event::End(TagEnd::Item) => {
                ancestors.pop();
            }
            _ => {}
        }
    }
    children
        .into_iter()
        .find(|sub_list| !sub_list.is_empty() && sub_list.iter().all(Option::is_some))
        .map(|sub_list| sub_list.into_iter().flatten().collect())
        .unwrap_or_default()
}

/// The colon may sit inside the emphasis, as in `**Name:** what it means`.
fn tier_in(item: &str) -> Option<Tier> {
    let (name, meaning) = item.split_once(':')?;
    let name = name.trim().trim_matches(MARKDOWN_EMPHASIS).trim();
    let meaning = meaning.trim_start_matches(MARKDOWN_EMPHASIS);
    let is_named = !name.is_empty() && meaning.starts_with(char::is_whitespace) && !meaning.trim().is_empty();
    is_named.then(|| Tier {
        name: name.to_string(),
        line: item.trim().to_string(),
    })
}

fn contains_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + word.len()..].chars().next();
        is_word_edge(before) && is_word_edge(after)
    })
}

fn is_word_edge(neighbour: Option<char>) -> bool {
    !neighbour.is_some_and(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(skill: &str) -> Vec<String> {
        parse(skill).into_iter().map(|tier| tier.name).collect()
    }

    fn tier(name: &str) -> Tier {
        Tier {
            name: name.to_string(),
            line: String::new(),
        }
    }

    #[test]
    fn tiers_are_the_first_sub_list_whose_items_are_all_named() {
        let skill = "---\nname: orchestration\n---\n\n\
            # Background\n  - Note: a top-level bullet.\n\n\
            - Keep to these:\n  - Review what an agent wrote.\n  - Note: say what you skipped.\n\
            - Before starting, present the following options:\n  - **Cheap:** one agent.\n    - Additional detail.\n\n  * Cheap (Swarm): many agents.\n\
            - Only use agents for:\n  - Research: reading many pages.\n\
            ```\n  - key: value\n```\n";
        assert_eq!(names(skill), ["Cheap", "Cheap (Swarm)"]);
        assert!(names("- Offer these:\n  - One agent.\n  - Ten agents.\n").is_empty());
    }

    #[test]
    fn the_packaged_skill_offers_tiers() {
        let packaged = include_str!("../../../../standards/skills/orchestration/SKILL.md");
        assert!(!names(packaged).is_empty());
    }

    #[test]
    fn the_owner_picks_by_opening_with_a_name_or_calling_it_a_tier() {
        let balanced = tier("Balanced");
        assert!(balanced.starts_label("Balanced (Recommended)"));
        assert!(!balanced.starts_label("Unbalanced"));

        assert!(!balanced.is_picked_by("balanced, and keep it short"));
        assert!(balanced.is_picked_by("Balanced."));
        assert!(balanced.is_picked_by("Balanced\nreview the change with two agents"));
        assert!(balanced.is_picked_by("Do it on the Balanced tier."));
        assert!(!balanced.is_picked_by("Balanced trees are slowing the page, look into it with agents"));
        assert!(!balanced.is_picked_by("Keep the tree balanced while you refactor"));
        assert!(!balanced.is_picked_by("balancedness"));
    }
}
