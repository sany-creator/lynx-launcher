use lynx_dioxus::LynxBridge;
use lynx_renderer::Value;
use serde_json::json;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

// Clay reports UTF-16 offsets; only edit complete graphemes.
fn byte_offset(text: &str, units: usize) -> Option<usize> {
    let mut offset = 0;
    for (i, g) in text.grapheme_indices(true) {
        if offset == units {
            return Some(i);
        }
        offset += g.encode_utf16().count();
    }
    (offset == units).then_some(text.len())
}

fn command(
    key: char,
    text: &str,
    selection: Range<usize>,
    killed: &mut String,
) -> Option<(&'static str, serde_json::Value)> {
    let a = byte_offset(text, selection.start)?;
    let b = byte_offset(text, selection.end)?;
    let left = &text[..a];
    let prev = || {
        left.grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    };
    let next = || b + text[b..].graphemes(true).next().map_or(0, str::len);
    let range = match key {
        'a' | 'e' | 'b' | 'f' => {
            let pos = match key {
                'a' => 0,
                'e' => text.len(),
                'b' if a == b => prev(),
                'b' => a,
                _ if a == b => next(),
                _ => b,
            };
            let index = text[..pos].encode_utf16().count();
            return Some((
                "setSelectionRange",
                json!({"selectionStart": index, "selectionEnd": index}),
            ));
        }
        'y' if killed.is_empty() => return None,
        'y' => a..b,
        'h' | 'd' | 'w' | 'u' | 'k' if a != b => a..b,
        'h' => prev()..a,
        'd' => b..next(),
        'u' => 0..a,
        'k' => b..text.len(),
        'w' => {
            left.unicode_word_indices()
                .next_back()
                .map_or(0, |(i, _)| i)..a
        }
        _ => return None,
    };
    if range.is_empty() && key != 'y' {
        return None;
    }
    if matches!(key, 'u' | 'k' | 'w') {
        *killed = text[range.clone()].to_owned();
    }
    let insert = if key == 'y' { killed.as_str() } else { "" };
    let end = range.start + insert.len();
    let mut value = text.to_owned();
    value.replace_range(range, insert);
    let pos = value
        .grapheme_indices(true)
        .find(|(i, _)| *i >= end)
        .map_or(value.len(), |(i, _)| i);
    let index = value[..pos].encode_utf16().count();
    Some(("setValue", json!({"value": value, "index": index})))
}

pub fn apply(
    bridge: &LynxBridge,
    key: char,
    text: &str,
    selection: Range<usize>,
    killed: &mut String,
) {
    let Some((method, params)) = command(key, text, selection, killed) else {
        return;
    };
    if let Err(err) = bridge.post_with_context(move |ctx, _| {
        if let Some(query) = ctx.element_query()
            && let Some(input) = query.find_by_id(ctx, ctx.root(), "query")?
        {
            ctx.invoke(input, method, Value::Json(&params.to_string()), None)?;
        }
        Ok(())
    }) {
        eprintln!("Cannot schedule input edit: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_uses_utf16_and_whole_graphemes() {
        let mut killed = String::new();
        let text = "a👩‍💻好";
        assert_eq!(
            command('f', text, 1..1, &mut killed).unwrap().1["selectionStart"],
            6
        );
        assert_eq!(
            command('b', text, 6..6, &mut killed).unwrap().1["selectionStart"],
            1
        );
        assert!(command('h', text, 2..2, &mut killed).is_none());
        assert_eq!(
            command('d', text, 1..1, &mut killed).unwrap().1,
            json!({"value":"a好","index":1})
        );
    }

    #[test]
    fn empty_yank_preserves_selection_and_cut_round_trips() {
        let mut killed = String::new();
        assert!(command('y', "abc", 1..2, &mut killed).is_none());
        assert_eq!(
            command('k', "abc", 1..2, &mut killed).unwrap().1["value"],
            "ac"
        );
        assert_eq!(
            command('y', "ac", 1..1, &mut killed).unwrap().1,
            json!({"value":"abc","index":2})
        );
        assert_eq!(
            command('w', "one two! ", 9..9, &mut killed).unwrap().1["value"],
            "one "
        );
        assert_eq!(killed, "two! ");
    }
}
