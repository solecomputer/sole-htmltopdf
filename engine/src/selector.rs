use std::fmt;
use std::rc::Rc;

use cssparser::{CowRcStr, SourceLocation, ToCss};
use selectors::attr::{AttrSelectorOperation, CaseSensitivity, NamespaceConstraint};
use selectors::context::MatchingContext;
use selectors::parser::{ParseRelative, Selector, SelectorParseErrorKind};
use selectors::{Element, OpaqueElement, SelectorImpl};

use crate::dom::{Node, NodeKind};

#[derive(Clone, Debug, Eq, PartialEq, Hash, Default)]
pub(crate) struct CssText(pub(crate) String);

impl ToCss for CssText {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        cssparser::serialize_identifier(&self.0, dest)
    }
}

impl<'a> From<&'a str> for CssText {
    fn from(value: &'a str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for CssText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl precomputed_hash::PrecomputedHash for CssText {
    fn precomputed_hash(&self) -> u32 {
        0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Flavour;

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) enum PseudoClass {
    Link,
    AnyLink,
    Visited,
    Lang(Vec<String>),
    Dir(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum PseudoElement {
    Before,
    After,
}

impl ToCss for PseudoClass {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        let text = match self {
            Self::Link => ":link",
            Self::AnyLink => ":any-link",
            Self::Visited => ":visited",
            Self::Lang(ranges) => {
                dest.write_str(":lang(")?;
                for (index, range) in ranges.iter().enumerate() {
                    if index != 0 {
                        dest.write_str(", ")?;
                    }
                    cssparser::serialize_string(range, dest)?;
                }
                ")"
            }
            Self::Dir(value) => {
                dest.write_str(":dir(")?;
                cssparser::serialize_identifier(value, dest)?;
                ")"
            }
        };
        dest.write_str(text)
    }
}

impl ToCss for PseudoElement {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        dest.write_str(match self {
            Self::Before => "::before",
            Self::After => "::after",
        })
    }
}

impl selectors::parser::NonTSPseudoClass for PseudoClass {
    type Impl = Flavour;

    fn is_active_or_hover(&self) -> bool {
        false
    }

    fn is_user_action_state(&self) -> bool {
        false
    }
}

impl selectors::parser::PseudoElement for PseudoElement {
    type Impl = Flavour;
}

impl SelectorImpl for Flavour {
    type ExtraMatchingData<'a> = ();
    type AttrValue = CssText;
    type Identifier = CssText;
    type LocalName = CssText;
    type NamespaceUrl = CssText;
    type NamespacePrefix = CssText;
    type BorrowedNamespaceUrl = CssText;
    type BorrowedLocalName = CssText;
    type NonTSPseudoClass = PseudoClass;
    type PseudoElement = PseudoElement;
}

#[derive(Default)]
pub(crate) struct Grammar {
    refused: std::cell::Cell<bool>,
}

impl<'i> selectors::parser::Parser<'i> for Grammar {
    type Impl = Flavour;
    type Error = SelectorParseErrorKind<'i>;

    fn parse_is_and_where(&self) -> bool {
        true
    }

    fn parse_has(&self) -> bool {
        true
    }

    fn parse_nth_child_of(&self) -> bool {
        true
    }

    fn parse_non_ts_pseudo_class(
        &self,
        location: SourceLocation,
        name: CowRcStr<'i>,
    ) -> Result<PseudoClass, cssparser::ParseError<'i, Self::Error>> {
        if name.eq_ignore_ascii_case("link") {
            return Ok(PseudoClass::Link);
        }
        if name.eq_ignore_ascii_case("any-link") {
            return Ok(PseudoClass::AnyLink);
        }
        if name.eq_ignore_ascii_case("visited") {
            return Ok(PseudoClass::Visited);
        }
        self.refused.set(true);
        Err(
            location.new_custom_error(SelectorParseErrorKind::UnsupportedPseudoClassOrElement(
                name,
            )),
        )
    }

    fn parse_non_ts_functional_pseudo_class<'t>(
        &self,
        name: CowRcStr<'i>,
        parser: &mut cssparser::Parser<'i, 't>,
        _after_part: bool,
    ) -> Result<PseudoClass, cssparser::ParseError<'i, Self::Error>> {
        if name.eq_ignore_ascii_case("lang") {
            if let Ok(ranges) = parser.parse_comma_separated(|part| {
                Ok::<_, cssparser::ParseError<'i, Self::Error>>(
                    part.expect_ident_or_string()?.to_string(),
                )
            }) {
                return Ok(PseudoClass::Lang(ranges));
            }
        } else if name.eq_ignore_ascii_case("dir")
            && let Ok(value) = parser.expect_ident().map(|word| word.to_ascii_lowercase())
            && parser.is_exhausted()
        {
            return Ok(PseudoClass::Dir(value));
        }
        self.refused.set(true);
        Err(
            parser.new_custom_error(SelectorParseErrorKind::UnsupportedPseudoClassOrElement(
                name,
            )),
        )
    }

    fn parse_pseudo_element(
        &self,
        location: SourceLocation,
        name: CowRcStr<'i>,
    ) -> Result<PseudoElement, cssparser::ParseError<'i, Self::Error>> {
        if name.eq_ignore_ascii_case("before") {
            Ok(PseudoElement::Before)
        } else if name.eq_ignore_ascii_case("after") {
            Ok(PseudoElement::After)
        } else {
            self.refused.set(true);
            Err(
                location.new_custom_error(SelectorParseErrorKind::UnsupportedPseudoClassOrElement(
                    name,
                )),
            )
        }
    }
}

pub(crate) type SelectorList = selectors::SelectorList<Flavour>;

pub(crate) fn parse_list(source: &str) -> Result<SelectorList, ()> {
    let mut input = cssparser::ParserInput::new(source);
    let mut parser = cssparser::Parser::new(&mut input);

    let mut depth = 0_u32;
    let mut previous = ' ';
    for current in source.chars() {
        match current {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ':' if depth > 0 && previous == ':' => return Err(()),
            _ => {}
        }
        previous = current;
    }
    let grammar = Grammar::default();
    let list =
        selectors::SelectorList::parse(&grammar, &mut parser, ParseRelative::No).map_err(|_| ())?;
    if grammar.refused.get() {
        return Err(());
    }
    Ok(list)
}

#[must_use]
fn language_matches(tag: &str, range: &str) -> bool {
    if tag.is_empty() || range.is_empty() {
        return tag.is_empty() && range.is_empty();
    }
    let mut subtags = tag.split('-');
    let mut pattern = range.split('-');
    let (Some(primary), Some(first)) = (subtags.next(), pattern.next()) else {
        return false;
    };
    if first != "*" && !primary.eq_ignore_ascii_case(first) {
        return false;
    }
    for wanted in pattern.filter(|part| *part != "*") {
        loop {
            let Some(actual) = subtags.next() else {
                return false;
            };
            if actual.eq_ignore_ascii_case(wanted) {
                break;
            }
            if actual.len() == 1 {
                return false;
            }
        }
    }
    true
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Direction {
    Ltr,
    Rtl,
}

#[derive(Clone, Copy, Debug)]
enum Declaration {
    Explicit(Direction),
    Auto,
}

impl Declaration {
    #[must_use]
    fn declared(node: &Node) -> Option<Self> {
        if node.namespace() != Some(&html5ever::ns!(html)) {
            return None;
        }
        let value = node.attr("dir")?;
        if value.eq_ignore_ascii_case("rtl") {
            Some(Self::Explicit(Direction::Rtl))
        } else if value.eq_ignore_ascii_case("ltr") {
            Some(Self::Explicit(Direction::Ltr))
        } else {
            value.eq_ignore_ascii_case("auto").then_some(Self::Auto)
        }
    }
}

#[must_use]
fn first_strong(text: &str) -> Option<Direction> {
    use unicode_bidi::{BidiClass, bidi_class};
    text.chars().find_map(|ch| {
        let class = bidi_class(ch);
        if matches!(class, BidiClass::R | BidiClass::AL) {
            Some(Direction::Rtl)
        } else {
            (class == BidiClass::L).then_some(Direction::Ltr)
        }
    })
}

#[must_use]
fn automatic_direction(root: &Node) -> Direction {
    if root.tag() == Some("input") {
        let kind = root.attr("type").unwrap_or_default().to_ascii_lowercase();
        if matches!(
            kind.as_str(),
            "date"
                | "month"
                | "week"
                | "time"
                | "datetime-local"
                | "number"
                | "range"
                | "color"
                | "checkbox"
                | "radio"
                | "file"
                | "image"
        ) {
            return Direction::Ltr;
        }
        return root
            .attr("value")
            .as_deref()
            .and_then(first_strong)
            .unwrap_or(Direction::Ltr);
    }

    let mut pending: Vec<_> = root.children.borrow().iter().rev().map(Rc::clone).collect();
    while let Some(node) = pending.pop() {
        if let NodeKind::Text(text) = &node.kind {
            if let Some(direction) = first_strong(&text.borrow()) {
                return direction;
            }
        } else if Declaration::declared(&node).is_none()
            && !(node.namespace() == Some(&html5ever::ns!(html))
                && matches!(node.tag(), Some("bdi" | "script" | "style" | "textarea")))
        {
            pending.extend(node.children.borrow().iter().rev().map(Rc::clone));
        }
    }
    Direction::Ltr
}

#[derive(Clone, Debug)]
pub(crate) struct El(pub(crate) Rc<Node>);

impl El {
    #[must_use]
    fn language(&self) -> String {
        std::iter::successors(Some(Rc::clone(&self.0)), |node| node.parent_node())
            .find_map(|node| node.attr("lang"))
            .unwrap_or_default()
    }

    #[must_use]
    fn direction(&self) -> Direction {
        for node in std::iter::successors(Some(Rc::clone(&self.0)), |node| node.parent_node()) {
            match Declaration::declared(&node) {
                Some(Declaration::Explicit(direction)) => return direction,
                Some(Declaration::Auto) => return automatic_direction(&node),
                None => {}
            }
            if node.namespace() == Some(&html5ever::ns!(html)) {
                if node.tag() == Some("bdi") {
                    return automatic_direction(&node);
                }
                if node.tag() == Some("input")
                    && node
                        .attr("type")
                        .is_some_and(|kind| kind.eq_ignore_ascii_case("tel"))
                {
                    return Direction::Ltr;
                }
            }
        }
        Direction::Ltr
    }

    fn local_name(&self) -> Option<&str> {
        self.0.tag()
    }

    fn siblings(&self) -> Vec<Rc<Node>> {
        let Some(parent) = self.0.parent_node() else {
            return Vec::new();
        };
        parent
            .children
            .borrow()
            .iter()
            .filter(|child| child.tag().is_some())
            .map(Rc::clone)
            .collect()
    }

    fn index_among_siblings(&self) -> Option<usize> {
        self.siblings()
            .iter()
            .position(|sibling| Rc::ptr_eq(sibling, &self.0))
    }
}

impl Element for El {
    type Impl = Flavour;

    fn opaque(&self) -> OpaqueElement {
        OpaqueElement::new(&*self.0)
    }

    fn parent_element(&self) -> Option<Self> {
        let parent = self.0.parent_node()?;
        parent.tag().is_some().then(|| Self(parent))
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        let index = self.index_among_siblings()?;
        let siblings = self.siblings();
        index
            .checked_sub(1)
            .and_then(|before| siblings.get(before).map(|node| Self(Rc::clone(node))))
    }

    fn next_sibling_element(&self) -> Option<Self> {
        let index = self.index_among_siblings()?;
        let siblings = self.siblings();
        siblings
            .get(index.saturating_add(1))
            .map(|node| Self(Rc::clone(node)))
    }

    fn first_element_child(&self) -> Option<Self> {
        self.0
            .children
            .borrow()
            .iter()
            .find(|child| child.tag().is_some())
            .map(|child| Self(Rc::clone(child)))
    }

    fn is_html_element_in_html_document(&self) -> bool {
        true
    }

    fn has_local_name(&self, name: &CssText) -> bool {
        self.local_name() == Some(name.as_ref())
    }

    fn has_namespace(&self, _namespace: &CssText) -> bool {
        true
    }

    fn is_same_type(&self, other: &Self) -> bool {
        self.local_name() == other.local_name()
    }

    fn attr_matches(
        &self,
        _namespace: &NamespaceConstraint<&CssText>,
        local_name: &CssText,
        operation: &AttrSelectorOperation<&CssText>,
    ) -> bool {
        self.0
            .attr(local_name.as_ref())
            .is_some_and(|value| operation.eval_str(&value))
    }

    fn has_attr_in_no_namespace(&self, local_name: &CssText) -> bool {
        self.0.attr(local_name.as_ref()).is_some()
    }

    fn has_id(&self, id: &CssText, case: CaseSensitivity) -> bool {
        self.0
            .attr("id")
            .is_some_and(|value| case.eq(value.as_bytes(), id.as_ref().as_bytes()))
    }

    fn has_class(&self, name: &CssText, case: CaseSensitivity) -> bool {
        self.0.attr("class").is_some_and(|value| {
            value
                .split_ascii_whitespace()
                .any(|class| case.eq(class.as_bytes(), name.as_ref().as_bytes()))
        })
    }

    fn is_empty(&self) -> bool {
        self.0
            .children
            .borrow()
            .iter()
            .all(|child| match &child.kind {
                NodeKind::Text(text) => text.borrow().trim().is_empty(),
                NodeKind::Comment => true,
                NodeKind::Document | NodeKind::Doctype { .. } | NodeKind::Element { .. } => false,
            })
    }

    fn is_root(&self) -> bool {
        self.0
            .parent_node()
            .is_none_or(|parent| parent.tag().is_none())
    }

    fn is_link(&self) -> bool {
        matches!(self.local_name(), Some("a" | "area"))
            && self.0.namespace() == Some(&html5ever::ns!(html))
            && self.0.attr("href").is_some()
    }

    fn match_non_ts_pseudo_class(
        &self,
        pseudo: &PseudoClass,
        _context: &mut MatchingContext<'_, Flavour>,
    ) -> bool {
        match pseudo {
            PseudoClass::Link | PseudoClass::AnyLink => self.is_link(),
            PseudoClass::Visited => false,
            PseudoClass::Lang(ranges) => {
                let tag = self.language();
                ranges.iter().any(|range| language_matches(&tag, range))
            }

            PseudoClass::Dir(value) => match self.direction() {
                Direction::Ltr => value == "ltr",
                Direction::Rtl => value == "rtl",
            },
        }
    }

    fn match_pseudo_element(
        &self,
        _pseudo: &PseudoElement,
        _context: &mut MatchingContext<'_, Flavour>,
    ) -> bool {
        true
    }

    fn is_pseudo_element(&self) -> bool {
        false
    }

    fn parent_node_is_shadow_root(&self) -> bool {
        false
    }

    fn containing_shadow_host(&self) -> Option<Self> {
        None
    }

    fn is_html_slot_element(&self) -> bool {
        false
    }

    fn has_custom_state(&self, _state: &CssText) -> bool {
        false
    }

    fn imported_part(&self, _name: &CssText) -> Option<CssText> {
        None
    }

    fn is_part(&self, _name: &CssText) -> bool {
        false
    }

    fn apply_selector_flags(&self, _flags: selectors::matching::ElementSelectorFlags) {}

    fn add_element_unique_hashes(&self, _filter: &mut selectors::bloom::BloomFilter) -> bool {
        false
    }
}

pub(crate) fn match_specificity(
    list: &SelectorList,
    node: &Rc<Node>,
    subject: Subject,
) -> Option<u32> {
    let element = El(Rc::clone(node));
    list.slice()
        .iter()
        .filter(|selector| match subject {
            Subject::Element => !selector.has_pseudo_element(),
            Subject::Pseudo(wanted) => selector.pseudo_element() == Some(&wanted),
        })
        .filter(|selector| matches(selector, &element, subject))
        .map(selectors::parser::Selector::specificity)
        .max()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Subject {
    Element,
    Pseudo(PseudoElement),
}

pub(crate) fn matches(selector: &Selector<Flavour>, element: &El, subject: Subject) -> bool {
    let mut caches = selectors::context::SelectorCaches::default();
    let mode = match subject {
        Subject::Element => selectors::matching::MatchingMode::Normal,
        Subject::Pseudo(_) => selectors::matching::MatchingMode::ForStatelessPseudoElement,
    };
    let mut context = MatchingContext::new(
        mode,
        None,
        &mut caches,
        selectors::context::QuirksMode::NoQuirks,
        selectors::context::NeedsSelectorFlags::No,
        selectors::matching::MatchingForInvalidation::No,
    );
    selectors::matching::matches_selector(selector, 0, None, element, &mut context)
}
