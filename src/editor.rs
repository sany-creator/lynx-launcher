use lynx_host::WindowInput;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
pub struct Editor {
    query: String,
    caret: usize,
    killed: String,
    preedit: String,
}

impl Editor {
    pub fn text(&self) -> &str {
        &self.query
    }

    pub fn composing(&self) -> bool {
        !self.preedit.is_empty()
    }

    pub fn visible_input(&self, limit: usize) -> (&str, &str, &str) {
        let (left, right) = self.query.split_at(self.caret);
        let tail = |s: &str, n: usize| {
            s.grapheme_indices(true)
                .rev()
                .nth(n)
                .map_or(0, |(i, g)| i + g.len())
        };
        let composed = &self.preedit[tail(&self.preedit, limit)..];
        let room = limit - composed.graphemes(true).count();
        let left_len = left.graphemes(true).take(room).count();
        let right_len = right.graphemes(true).take(room).count();
        let after = right_len.min((room / 2).max(room - left_len));
        let end = right
            .grapheme_indices(true)
            .nth(after)
            .map_or(right.len(), |(i, _)| i);
        (&left[tail(left, room - after)..], composed, &right[..end])
    }

    // Replacing a range can join the graphemes on either side of it.
    fn replace_range(&mut self, range: Range<usize>, text: &str) -> bool {
        if range.is_empty() && text.is_empty() {
            return false;
        }
        let end = range.start + text.len();
        self.query.replace_range(range, text);
        self.caret = self
            .query
            .grapheme_indices(true)
            .find(|(i, _)| *i >= end)
            .map_or(self.query.len(), |(i, _)| i);
        true
    }

    /// Returns whether committed text changed and results need refreshing.
    pub fn edit(&mut self, event: WindowInput) -> bool {
        use WindowInput::*;
        match event {
            Preedit(text) => {
                self.preedit = text;
                return false;
            }
            Text(text) => {
                self.preedit.clear();
                return self.replace_range(self.caret..self.caret, &text);
            }
            Escape => return self.replace_range(0..self.query.len(), ""),
            Ctrl('y') => return self.replace_range(self.caret..self.caret, &self.killed.clone()),
            _ => {}
        }
        let (left, right) = self.query.split_at(self.caret);
        let prev = || {
            left.grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
        };
        let next = || self.caret + right.graphemes(true).next().map_or(0, str::len);
        let range = match event {
            Ctrl(key @ ('a' | 'e' | 'b' | 'f')) => {
                self.caret = match key {
                    'a' => 0,
                    'e' => self.query.len(),
                    'b' => prev(),
                    _ => next(),
                };
                return false;
            }
            Ctrl('u') => 0..self.caret,
            Ctrl('k') => self.caret..self.query.len(),
            Ctrl('w') => {
                let start = left
                    .unicode_word_indices()
                    .next_back()
                    .map_or(0, |(i, _)| i);
                start..self.caret
            }
            Backspace | Ctrl('h') => prev()..self.caret,
            Ctrl('d') => self.caret..next(),
            _ => return false,
        };
        if !range.is_empty() && matches!(event, Ctrl('u' | 'k' | 'w')) {
            self.killed = self.query[range.clone()].to_owned();
        }
        self.replace_range(range, "")
    }
}
