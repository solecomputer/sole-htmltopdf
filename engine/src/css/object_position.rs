use super::colour_function::nothing_but_important_left;
use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::{BoxWidthRules, ObjectPosition};
use cssparser::{Parser, Token};

enum PositionError {
    Malformed,
    Unsupported(&'static str),
}

impl PositionError {
    fn outcome(self) -> Outcome {
        match self {
            Self::Malformed => Outcome::Malformed,
            Self::Unsupported(reason) => unsupported(reason),
        }
    }
}

enum Component {
    Horizontal(f32),
    Vertical(f32),
    Centre,
    Fraction(f32),
}

fn unsupported(reason: &str) -> Outcome {
    Outcome::Refused(format!("object-position: {reason}"))
}

#[must_use = "a refused component must not apply a partial position"]
fn component(parser: &mut Parser<'_, '_>) -> Result<Component, PositionError> {
    let token = parser.next().map_err(|_| PositionError::Malformed)?;
    if let Token::Ident(word) = token {
        return match word.to_ascii_lowercase().as_str() {
            "top" => Ok(Component::Vertical(0.0)),
            "bottom" => Ok(Component::Vertical(1.0)),
            "left" => Ok(Component::Horizontal(0.0)),
            "right" => Ok(Component::Horizontal(1.0)),
            "center" => Ok(Component::Centre),
            "revert" | "revert-layer" | "x-start" | "x-end" | "y-start" | "y-end" => Err(
                PositionError::Unsupported("logical position or cascade reversion"),
            ),
            _ => Err(PositionError::Malformed),
        };
    }
    if let Token::Percentage { unit_value, .. } = token {
        return Ok(Component::Fraction(*unit_value));
    }
    if matches!(token, Token::Number { value: 0.0, .. }) {
        return Ok(Component::Fraction(0.0));
    }
    if let Token::Dimension { unit, value, .. } = token {
        let known = super::calc::length_of(0.0, unit).is_some();
        if known && *value == 0.0 {
            return Ok(Component::Fraction(0.0));
        }
        if !known {
            let lower = unit.to_ascii_lowercase();
            let relative = lower.strip_prefix(['s', 'l', 'd']).unwrap_or(&lower);
            if !matches!(relative, "vw" | "vh" | "vi" | "vb" | "vmin" | "vmax")
                && !matches!(
                    lower.as_str(),
                    "ex" | "rex"
                        | "ch"
                        | "rch"
                        | "cap"
                        | "rcap"
                        | "ic"
                        | "ric"
                        | "lh"
                        | "rlh"
                        | "cqw"
                        | "cqh"
                        | "cqi"
                        | "cqb"
                        | "cqmin"
                        | "cqmax"
                )
            {
                return Err(PositionError::Malformed);
            }
        }
        return Err(PositionError::Unsupported("length offset"));
    }
    if matches!(token, Token::Function(_)) {
        return Err(PositionError::Unsupported("position function"));
    }
    Err(PositionError::Malformed)
}

fn position(parser: &mut Parser<'_, '_>) -> Outcome {
    use Component::{Centre, Fraction, Horizontal, Vertical};
    if let Ok(word) = parser.try_parse(|p| {
        let word = p.expect_ident().map_err(|_| ())?.to_ascii_lowercase();
        if matches!(word.as_str(), "initial" | "unset" | "inherit") {
            Ok(word)
        } else {
            Err(())
        }
    }) {
        return Outcome::Value(Property::ObjectPosition(
            (word != "inherit").then(ObjectPosition::default),
        ));
    }
    let first = match component(parser) {
        Ok(value) => value,
        Err(error) => return error.outcome(),
    };
    let second = if nothing_but_important_left(parser) {
        Centre
    } else {
        match component(parser) {
            Ok(value) => value,
            Err(error) => return error.outcome(),
        }
    };
    if !nothing_but_important_left(parser) {
        return unsupported("more than two components");
    }
    let (x, y) =
        match (first, second) {
            (Horizontal(x) | Fraction(x), Vertical(y) | Fraction(y))
            | (Vertical(y), Horizontal(x)) => (x, y),
            (Horizontal(x) | Fraction(x), Centre) | (Centre, Horizontal(x)) => (x, 0.5),
            (Vertical(y), Centre) | (Centre, Vertical(y) | Fraction(y)) => (0.5, y),
            (Centre, Centre) => (0.5, 0.5),
            (Horizontal(_) | Fraction(_), Horizontal(_))
            | (Vertical(_), Vertical(_) | Fraction(_)) => return Outcome::Malformed,
        };
    ObjectPosition::new(x, y).map_or_else(
        || unsupported("percentage outside 0% to 100%"),
        |value| Outcome::Value(Property::ObjectPosition(Some(value))),
    )
}

pub(super) fn value_of(
    name: &str,
    parser: &mut Parser<'_, '_>,
    rules: BoxWidthRules,
) -> Option<Outcome> {
    (name == "object-position" && rules == BoxWidthRules::Admitted).then(|| position(parser))
}
