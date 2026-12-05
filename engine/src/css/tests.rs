
use super::{Property, parse_declarations};

#[test]
fn list_item_keyword_is_typed_and_validated() {
    for css in ["display:list-item", "display:LIST-ITEM !important"] {
        let parsed = parse_declarations(css);
        assert!(
            matches!(parsed.declarations.as_slice(), [value] if matches!(value.property, Property::DisplayListItem))
        );
        assert!(parsed.unsupported.is_empty());
        assert!(parsed.translated.is_empty());
        assert!(parsed.malformed.is_empty());
    }
    let malformed = parse_declarations("display:list-item banana");
    assert!(malformed.declarations.is_empty());
    assert!(!malformed.malformed.is_empty());
}
