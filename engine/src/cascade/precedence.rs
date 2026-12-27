use super::{Declared, Node, css};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    UserAgentNormal,
    UserNormal,
    AuthorNormal,
    AuthorImportant,
    UserImportant,
    UserAgentImportant,
}

const fn tier(origin: css::Origin, important: bool) -> Tier {
    match (origin, important) {
        (css::Origin::UserAgent, false) => Tier::UserAgentNormal,
        (css::Origin::User, false) => Tier::UserNormal,
        (css::Origin::Author, false) => Tier::AuthorNormal,
        (css::Origin::Author, true) => Tier::AuthorImportant,
        (css::Origin::User, true) => Tier::UserImportant,
        (css::Origin::UserAgent, true) => Tier::UserAgentImportant,
    }
}

pub(super) fn ordered_declarations<'a>(
    node: &std::rc::Rc<Node>,
    rules: &'a [css::Rule],
    inline: Option<&'a css::Parsed>,
    hints: &'a [Declared],
    subject: crate::selector::Subject,
) -> Vec<&'a Declared> {
    let mut candidates: Vec<(Tier, u32, usize, &Declared)> = Vec::new();

    for declared in hints {
        candidates.push((tier(css::Origin::Author, false), 0, 0, declared));
    }
    for (position, rule) in rules.iter().enumerate() {
        let Some(specificity) = crate::selector::match_specificity(&rule.selectors, node, subject)
        else {
            continue;
        };
        for declared in &rule.declarations {
            candidates.push((
                tier(rule.origin, declared.important),
                specificity,
                position,
                declared,
            ));
        }
    }

    for declared in inline.iter().flat_map(|parsed| &parsed.declarations) {
        candidates.push((
            tier(css::Origin::Author, declared.important),
            u32::MAX,
            usize::MAX,
            declared,
        ));
    }
    candidates.sort_by_key(|(tier, specificity, position, _)| (*tier, *specificity, *position));
    candidates
        .into_iter()
        .map(|(_, _, _, declared)| declared)
        .collect()
}
