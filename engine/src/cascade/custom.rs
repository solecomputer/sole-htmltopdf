use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use cssparser::{ParseError, Parser, ParserInput, Token};

use super::{Declared, Diagnostics};
use crate::contracts::{CustomName, CustomValue, DeferredDeclaration, Env, Resolved};
use crate::css::Property;

const MAX_NAMES: usize = 4096;

const DOCUMENT_BUDGET: usize = 256 * 1024 * 1024;

const ENTRY_OVERHEAD: usize = 64;

const REMEMBERED_DECLARATIONS: usize = 256;

pub(super) struct CustomState {
    remaining: usize,
    spent_said: bool,
    seen: HashSet<String>,
}

impl CustomState {
    pub(super) fn new() -> Self {
        Self {
            remaining: DOCUMENT_BUDGET,
            spent_said: false,
            seen: HashSet::new(),
        }
    }

    fn charge(&mut self, bytes: usize) -> bool {
        if let Some(left) = self.remaining.checked_sub(bytes) {
            self.remaining = left;
            true
        } else {
            self.remaining = 0;
            false
        }
    }

    fn is_new(&mut self, key: String) -> bool {
        if self.seen.contains(&key) {
            return false;
        }
        if self.seen.len() < REMEMBERED_DECLARATIONS {
            self.seen.insert(key);
        }
        true
    }

    fn say_if_spent(&mut self, diagnostics: &mut Diagnostics) {
        if self.remaining == 0 && !self.spent_said {
            self.spent_said = true;
            diagnostics.translated.record(
                "var(): the document's custom property budget is spent, later uses are invalid",
            );
        }
    }
}

enum Lookup<'e> {
    Value(&'e str),
    Missing,
}

struct Use {
    start: usize,
    end: usize,
    name: String,
    fallback: Option<(usize, usize)>,
}

fn collect(text: &str) -> Option<Vec<Use>> {
    let mut input = ParserInput::new(text);
    let mut parser = Parser::new(&mut input);
    let mut found = Vec::new();
    collect_in(&mut parser, 0, &mut found).then_some(found)
}

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "cssparser's Token is an outside enum; only the three block openers matter here"
)]
fn collect_in(parser: &mut Parser<'_, '_>, depth: usize, out: &mut Vec<Use>) -> bool {
    loop {
        let start = parser.position().byte_index();
        let Ok(token) = parser.next_including_whitespace().cloned() else {
            return true;
        };
        let is_var = match token {
            Token::Function(name) => name.eq_ignore_ascii_case("var"),
            Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => false,
            _ => continue,
        };
        if depth >= crate::css::MAX_VAR_NESTING {
            return false;
        }
        let mut found: Option<(String, Option<(usize, usize)>)> = None;
        let mut sound = true;
        let walked: Result<(), ParseError<'_, ()>> = parser.parse_nested_block(|inner| {
            if is_var {
                let Ok(Token::Ident(name)) = inner.next().cloned() else {
                    sound = false;
                    return Ok(());
                };
                if CustomName::try_new(&name).is_none() {
                    sound = false;
                    return Ok(());
                }
                let fallback = match inner.next() {
                    Ok(Token::Comma) => {
                        let from = inner.position().byte_index();
                        while inner.next_including_whitespace().is_ok() {}
                        Some((from, inner.position().byte_index()))
                    }
                    Err(_) => None,
                    Ok(_) => {
                        sound = false;
                        return Ok(());
                    }
                };
                found = Some((name.to_string(), fallback));
            } else {
                sound = collect_in(inner, depth + 1, out);
            }
            Ok(())
        });
        let end = parser.position().byte_index();
        if !sound || walked.is_err() {
            return false;
        }
        if let Some((name, fallback)) = found {
            out.push(Use {
                start,
                end,
                name,
                fallback,
            });
        }
    }
}

fn substitute<'e>(
    text: &str,
    lookup: &dyn Fn(&str) -> Lookup<'e>,
    state: &mut CustomState,
    depth: usize,
) -> Option<String> {
    if depth > crate::css::MAX_VAR_NESTING || !state.charge(text.len()) {
        return None;
    }
    let uses = collect(text)?;
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for found in &uses {
        out.push_str(text.get(cursor..found.start)?);
        cursor = found.end;
        out.push(' ');
        match lookup(&found.name) {
            Lookup::Value(value) => {
                if !state.charge(value.len()) {
                    return None;
                }
                out.push_str(value);
            }
            Lookup::Missing => {
                let (from, to) = found.fallback?;
                let fallback = text.get(from..to)?.trim();
                out.push_str(&substitute(fallback, lookup, state, depth + 1)?);
            }
        }
        out.push(' ');
        if out.len() > crate::css::MAX_VAR_TEXT_BYTES {
            return None;
        }
    }

    out.push_str(text.get(cursor..)?);
    if out.len() > crate::css::MAX_VAR_TEXT_BYTES || crate::css::scan_var_text(&out).unusable {
        return None;
    }
    Some(out.trim().to_owned())
}

fn references(text: &str, depth: usize, out: &mut Vec<String>) {
    if depth > crate::css::MAX_VAR_NESTING {
        return;
    }
    let Some(uses) = collect(text) else {
        return;
    };
    for found in uses {
        if let Some(fallback) = found.fallback.and_then(|(from, to)| text.get(from..to)) {
            references(fallback, depth + 1, out);
        }
        out.push(found.name);
    }
}

fn may_hold_var(text: &str) -> bool {
    text.contains('(')
}

struct Node {
    edges: Vec<usize>,
    index: Option<usize>,
    low: usize,
    on_stack: bool,
}

fn cycles(edges: Vec<Vec<usize>>) -> (Vec<bool>, Vec<usize>) {
    let mut nodes: Vec<Node> = edges
        .into_iter()
        .map(|edges| Node {
            edges,
            index: None,
            low: 0,
            on_stack: false,
        })
        .collect();
    let mut cyclic = vec![false; nodes.len()];
    let mut finished = Vec::with_capacity(nodes.len());
    let mut counter = 0_usize;
    let mut stack: Vec<usize> = Vec::new();
    for root in 0..nodes.len() {
        if nodes.get(root).is_none_or(|node| node.index.is_some()) {
            continue;
        }
        let mut calls: Vec<(usize, usize)> = vec![(root, 0)];
        enter(&mut nodes, root, &mut counter, &mut stack);
        while let Some(&(at, next)) = calls.last() {
            let step = nodes.get(at).and_then(|node| node.edges.get(next).copied());
            if let Some(to) = step {
                if let Some(call) = calls.last_mut() {
                    call.1 += 1;
                }
                match nodes.get(to).map(|node| (node.index, node.on_stack)) {
                    Some((None, _)) => {
                        enter(&mut nodes, to, &mut counter, &mut stack);
                        calls.push((to, 0));
                    }
                    Some((Some(seen), true)) => lower(&mut nodes, at, seen),
                    Some((Some(_), false)) | None => {}
                }
                continue;
            }
            calls.pop();
            let (low, index) = nodes
                .get(at)
                .map_or((0, 0), |node| (node.low, node.index.unwrap_or(0)));
            if let Some(&(parent, _)) = calls.last() {
                lower(&mut nodes, parent, low);
            }
            if low == index {
                let mut members = Vec::new();
                while let Some(member) = stack.pop() {
                    if let Some(node) = nodes.get_mut(member) {
                        node.on_stack = false;
                    }
                    members.push(member);
                    if member == at {
                        break;
                    }
                }
                let loops = nodes.get(at).is_some_and(|node| node.edges.contains(&at));
                if members.len() > 1 || loops {
                    for member in &members {
                        if let Some(flag) = cyclic.get_mut(*member) {
                            *flag = true;
                        }
                    }
                }
                finished.extend(members);
            }
        }
    }
    (cyclic, finished)
}

fn enter(nodes: &mut [Node], at: usize, counter: &mut usize, stack: &mut Vec<usize>) {
    if let Some(node) = nodes.get_mut(at) {
        node.index = Some(*counter);
        node.low = *counter;
        node.on_stack = true;
    }
    *counter += 1;
    stack.push(at);
}

fn lower(nodes: &mut [Node], at: usize, to: usize) {
    if let Some(node) = nodes.get_mut(at) {
        node.low = node.low.min(to);
    }
}

pub(super) fn environment(
    ordered: &[&Declared],
    parent: Option<&Arc<Env>>,
    state: &mut CustomState,
    diagnostics: &mut Diagnostics,
) -> Option<Arc<Env>> {
    let mut winners: BTreeMap<CustomName, CustomValue> = BTreeMap::new();
    let mut dropped = false;
    for declared in ordered {
        let Property::Custom { name, value } = &declared.property else {
            continue;
        };
        if winners.len() >= MAX_NAMES && !winners.contains_key(name) {
            dropped = true;
            continue;
        }

        winners.insert(name.clone(), value.clone());
    }
    if dropped {
        diagnostics.translated.record(
            "custom properties: more than 4096 names on one element, every variable there is invalid",
        );
        return Some(Arc::new(Env::sealed(parent.map(Arc::clone))));
    }
    if winners.is_empty() {
        return parent.map(Arc::clone);
    }
    let kept: usize = winners
        .iter()
        .map(|(name, value)| match value {
            CustomValue::Text(text) => name.as_str().len() + text.len() + ENTRY_OVERHEAD,
            CustomValue::Invalid => name.as_str().len() + ENTRY_OVERHEAD,
        })
        .sum();
    if !state.charge(kept) {
        state.say_if_spent(diagnostics);
        return Some(Arc::new(Env::sealed(parent.map(Arc::clone))));
    }
    let resolved = resolve(&winners, parent, state);
    state.say_if_spent(diagnostics);

    if state.remaining == 0 {
        return Some(Arc::new(Env::sealed(parent.map(Arc::clone))));
    }
    Some(Arc::new(Env::new(resolved, parent.map(Arc::clone))))
}

fn resolve(
    winners: &BTreeMap<CustomName, CustomValue>,
    parent: Option<&Arc<Env>>,
    state: &mut CustomState,
) -> BTreeMap<CustomName, Resolved> {
    let entries: Vec<(&CustomName, &CustomValue)> = winners.iter().collect();
    let positions: BTreeMap<&CustomName, usize> = entries
        .iter()
        .enumerate()
        .map(|(position, (name, _))| (*name, position))
        .collect();
    let edges = entries
        .iter()
        .map(|(_, value)| {
            let mut asked = Vec::new();
            if let CustomValue::Text(text) = value
                && may_hold_var(text)
                && state.charge(text.len())
            {
                references(text, 0, &mut asked);
            }
            asked
                .iter()
                .filter_map(|name| CustomName::try_new(name))
                .filter_map(|name| positions.get(&name).copied())
                .collect()
        })
        .collect();
    let (cyclic, order) = cycles(edges);
    let mut resolved: BTreeMap<CustomName, Resolved> = BTreeMap::new();
    for position in order {
        let Some((name, value)) = entries.get(position) else {
            continue;
        };
        let outcome = match value {
            CustomValue::Invalid => Resolved::Invalid,
            CustomValue::Text(_) if cyclic.get(position).copied().unwrap_or(true) => {
                Resolved::Invalid
            }
            CustomValue::Text(text) if !may_hold_var(text) => Resolved::Value(Arc::clone(text)),
            CustomValue::Text(text) => {
                let lookup = |asked: &str| lookup_in(asked, Some(&resolved), parent);
                match substitute(text, &lookup, state, 0) {
                    Some(done) => Resolved::Value(Arc::from(done)),
                    None => Resolved::Invalid,
                }
            }
        };

        resolved.insert((*name).clone(), outcome);
    }
    resolved
}

fn lookup_in<'e>(
    asked: &str,
    own: Option<&'e BTreeMap<CustomName, Resolved>>,
    parent: Option<&'e Arc<Env>>,
) -> Lookup<'e> {
    let Some(name) = CustomName::try_new(asked) else {
        return Lookup::Missing;
    };
    let found = own
        .and_then(|map| map.get(&name))
        .or_else(|| parent.and_then(|env| env.lookup(&name)));
    match found {
        Some(Resolved::Value(value)) => Lookup::Value(value),
        Some(Resolved::Invalid) | None => Lookup::Missing,
    }
}

#[must_use]
pub(super) fn prepare(
    ordered: &[&Declared],
    env: Option<&Arc<Env>>,
    state: &mut CustomState,
    diagnostics: &mut Diagnostics,
    rules: crate::contracts::BoxWidthRules,
) -> Vec<Property> {
    let mut properties = Vec::with_capacity(ordered.len());
    for declared in ordered {
        if let Property::Deferred(held) = &declared.property {
            properties.extend(expand(held, env, state, diagnostics, rules));
        } else if !matches!(declared.property, Property::Custom { .. }) {
            properties.push(declared.property.clone());
        }
    }
    properties
}

pub(super) fn expand(
    deferred: &DeferredDeclaration,
    env: Option<&Arc<Env>>,
    state: &mut CustomState,
    diagnostics: &mut Diagnostics,
    rules: crate::contracts::BoxWidthRules,
) -> Vec<Property> {
    let lookup = |asked: &str| lookup_in(asked, None, env);
    let Some(text) = substitute(&deferred.text, &lookup, state, 0) else {
        state.say_if_spent(diagnostics);

        let key = format!("{}\u{0}\u{0}{}", deferred.name, deferred.text);
        if state.is_new(key) {
            diagnostics.translated.record(&format!(
                "{}: var() has no usable value, the declaration is skipped",
                deferred.name
            ));
        }
        return Vec::new();
    };
    let parsed =
        crate::css::parse_substituted(&deferred.name, &text, deferred.base.as_deref(), rules);

    let said = !(parsed.malformed.is_empty()
        && parsed.unsupported.is_empty()
        && parsed.translated.is_empty());
    if said && state.is_new(format!("{}\u{0}{text}", deferred.name)) {
        diagnostics.absorb(&parsed);
    }
    parsed
        .declarations
        .into_iter()
        .map(|declared| declared.property)
        .collect()
}
