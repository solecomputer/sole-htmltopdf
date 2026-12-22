use crate::reader_text::{Lane, is_zero_width, lane_of};

#[must_use]
pub(crate) fn units(word: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut previous: Option<char> = None;
    for (offset, character) in word.char_indices() {
        if let Some(before) = previous
            && may_break(before, character)
            && let Some(piece) = word.get(start..offset)
        {
            found.push(piece);
            start = offset;
        }
        previous = Some(character);
    }
    if let Some(piece) = word.get(start..)
        && !piece.is_empty()
    {
        found.push(piece);
    }
    found
}

fn may_break(before: char, after: char) -> bool {
    (is_ideographic(before) || is_ideographic(after))
        && !is_zero_width(after)
        && before != '\u{200d}'
        && !opens(before)
        && !closes(after)
}

fn is_ideographic(character: char) -> bool {
    matches!(lane_of(character), Lane::Chinese | Lane::Japanese)
        || matches!(character, '\u{20000}'..='\u{3fffd}')
}

fn opens(character: char) -> bool {
    matches!(
        character,
        '(' | '[' | '{' | '“' | '‘' | '（' | '［' | '｛' | '「' | '『' | '【' | '〈' | '《' | '〔'
    )
}

fn closes(character: char) -> bool {
    matches!(
        character,
        ')' | ']'
            | '}'
            | ','
            | '.'
            | '!'
            | '?'
            | ':'
            | ';'
            | '”'
            | '’'
            | '）'
            | '］'
            | '｝'
            | '」'
            | '』'
            | '】'
            | '〉'
            | '》'
            | '〕'
            | '、'
            | '。'
            | '，'
            | '．'
            | '！'
            | '？'
            | '：'
            | '；'
            | '・'
            | 'ー'
            | 'ぁ'
            | 'ぃ'
            | 'ぅ'
            | 'ぇ'
            | 'ぉ'
            | 'っ'
            | 'ゃ'
            | 'ゅ'
            | 'ょ'
            | 'ァ'
            | 'ィ'
            | 'ゥ'
            | 'ェ'
            | 'ォ'
            | 'ッ'
            | 'ャ'
            | 'ュ'
            | 'ョ'
    )
}
